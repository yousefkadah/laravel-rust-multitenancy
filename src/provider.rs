//! The service provider that installs tenancy into an application.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use laravel_db::db::migrations::Migrations;

use crate::bootstrappers::session::ScopeSessions;
use crate::bootstrappers::{Bootstrapper, BootstrapperKind, BootstrapperRegistry};
use crate::config::TenancyConfig;
use crate::database::{DatabaseDriver, DatabaseManager, DatabaseManagerRegistry};
use crate::features::{Feature, TenantAssets};
use crate::identification::{
    IdentificationStrategy, IdentifyTenant, NotFound, Resolver, ResolverRegistry,
    TenantNotFoundHandler,
};
use crate::lifecycle::{LifecycleJob, Pipeline};
use crate::tenancy::{Parts, SeederFn, Tenancy};
use crate::tenant::{DatabaseTenantRepository, IdGenerator, TenantRepository, UuidV7Generator};

/// Builds the tenant repository from the central connection's name.
type RepositoryFactory = Arc<dyn Fn(&str) -> Arc<dyn TenantRepository> + Send + Sync>;

/// The environment variable `tenants:run` sets in the child process it starts, naming the tenant
/// the whole process runs as.
pub const RUN_TENANT_ENV: &str = "TENANCY_RUN_TENANT";

/// Installs tenancy: the central migrations, the [`Tenancy`] service, identification
/// middleware, the cache wrapper, session scoping and the `tenants:*` commands.
///
/// ```ignore
/// use laravel::Application;
///
/// Application::configure().with_providers(|providers| {
///     providers.add(
///         tenancy::TenancyServiceProvider::new()
///             .tenant_migrations(laravel::db::migrations!("database/migrations/tenant")),
///     );
/// });
/// ```
#[derive(Clone)]
pub struct TenancyServiceProvider {
    migrations: Migrations,
    seeder: Option<SeederFn>,
    bootstrappers: BootstrapperRegistry,
    repository: RepositoryFactory,
    ids: Arc<dyn IdGenerator>,
    database_managers: Vec<(DatabaseDriver, Arc<dyn DatabaseManager>)>,
    resolvers: ResolverRegistry,
    not_found: Arc<dyn TenantNotFoundHandler>,
    create_pipeline: Pipeline,
    delete_pipeline: Pipeline,
    features: Vec<Arc<dyn Feature>>,
}

impl Default for TenancyServiceProvider {
    fn default() -> Self {
        Self {
            migrations: Migrations::default(),
            seeder: None,
            bootstrappers: BootstrapperRegistry::with_defaults(),
            repository: Arc::new(|central| Arc::new(DatabaseTenantRepository::new(central))),
            ids: Arc::new(UuidV7Generator),
            database_managers: Vec::new(),
            resolvers: ResolverRegistry::with_defaults(),
            not_found: Arc::new(NotFound),
            create_pipeline: Pipeline::create(),
            delete_pipeline: Pipeline::delete(),
            features: vec![Arc::new(TenantAssets)],
        }
    }
}

impl std::fmt::Debug for TenancyServiceProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TenancyServiceProvider")
            .field("seeder", &self.seeder.is_some())
            .field("bootstrappers", &self.bootstrappers)
            .field("resolvers", &self.resolvers)
            .field("create_pipeline", &self.create_pipeline)
            .field("delete_pipeline", &self.delete_pipeline)
            .field(
                "features",
                &self.features.iter().map(|f| f.name()).collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

impl TenancyServiceProvider {
    /// A provider with no tenant migrations yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The migrations every tenant database gets, usually
    /// `laravel::db::migrations!("database/migrations/tenant")`. The central `migrate` command
    /// never runs them.
    #[must_use]
    pub fn tenant_migrations(mut self, migrations: Migrations) -> Self {
        self.migrations.add(migrations);
        self
    }

    /// The seeder that `tenants:seed` and `TENANCY_SEED_DATABASE=true` run in each tenant
    /// database, such as a `#[seeder]` function.
    #[must_use]
    pub fn tenant_seeder<F, Fut>(mut self, seeder: F) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        self.seeder = Some(Arc::new(move || Box::pin(seeder())));
        self
    }

    /// Store tenants somewhere else than the central `tenants` and `domains` tables, or wrap the
    /// default in a [`CachedTenantRepository`](crate::tenant::CachedTenantRepository). The
    /// closure gets the central connection's name.
    #[must_use]
    pub fn repository<R, F>(mut self, factory: F) -> Self
    where
        R: TenantRepository,
        F: Fn(&str) -> R + Send + Sync + 'static,
    {
        self.repository = Arc::new(move |central| Arc::new(factory(central)));
        self
    }

    /// Generate IDs for tenants created without one with `generator` instead of UUIDv7.
    #[must_use]
    pub fn id_generator(mut self, generator: impl IdGenerator) -> Self {
        self.ids = Arc::new(generator);
        self
    }

    /// Create and drop tenant databases on `driver` with `manager` instead of the built-in
    /// one.
    #[must_use]
    pub fn database_manager(
        mut self,
        driver: DatabaseDriver,
        manager: impl DatabaseManager,
    ) -> Self {
        self.database_managers.push((driver, Arc::new(manager)));
        self
    }

    /// Identify requests of `strategy` with `resolver` instead of the built-in one.
    #[must_use]
    pub fn resolver(mut self, strategy: IdentificationStrategy, resolver: impl Resolver) -> Self {
        self.resolvers.register(strategy, resolver);
        self
    }

    /// Answer requests that name no tenant with `handler` instead of a `404`.
    #[must_use]
    pub fn on_tenant_not_found(mut self, handler: impl TenantNotFoundHandler) -> Self {
        self.not_found = Arc::new(handler);
        self
    }

    /// Add `job` to the end of the create pipeline, after the tenant's database is created,
    /// migrated and seeded.
    #[must_use]
    pub fn on_create(mut self, job: impl LifecycleJob) -> Self {
        self.create_pipeline.push(job);
        self
    }

    /// Add `job` to the end of the delete pipeline, after the tenant's database is dropped and
    /// its domains deleted, before its row is.
    #[must_use]
    pub fn on_delete(mut self, job: impl LifecycleJob) -> Self {
        self.delete_pipeline.push(job);
        self
    }

    /// Add a [`Feature`] that registers itself at startup.
    #[must_use]
    pub fn feature(mut self, feature: impl Feature) -> Self {
        self.features.push(Arc::new(feature));
        self
    }

    /// Add a [`Bootstrapper`] of your own.
    #[must_use]
    pub fn bootstrapper(mut self, bootstrapper: impl Bootstrapper) -> Self {
        self.bootstrappers.add(bootstrapper);
        self
    }

    /// Use `bootstrapper` for `kind` instead of the built-in one. It runs when `kind` is in
    /// `TENANCY_BOOTSTRAPPERS`.
    #[must_use]
    pub fn bootstrapper_for(
        mut self,
        kind: BootstrapperKind,
        bootstrapper: impl Bootstrapper,
    ) -> Self {
        self.bootstrappers.register(kind, bootstrapper);
        self
    }
}

impl ServiceProvider for TenancyServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
        let tenancy = config.section::<TenancyConfig>().clone();
        for bootstrapper in self.bootstrappers.enabled(&tenancy) {
            bootstrapper.configure(config, &tenancy);
        }
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
        app.migrations()
            .add(laravel::db::migrations!("database/migrations"));

        let provider = self.clone();
        app.singleton(move |app: Container| {
            let provider = provider.clone();
            async move {
                let config = app.config();
                let tenancy = config.section::<TenancyConfig>().clone();
                let central = tenancy.central_connection_name(config);
                let mut databases =
                    DatabaseManagerRegistry::with_defaults(tenancy.postgres_mode()?);
                for (driver, manager) in &provider.database_managers {
                    databases.insert(*driver, Arc::clone(manager));
                }
                let resolvers = provider
                    .resolvers
                    .clone()
                    .cached(Duration::from_secs(tenancy.resolver_cache_ttl));
                Ok(Tenancy::new(Parts {
                    databases,
                    resolvers,
                    not_found: Arc::clone(&provider.not_found),
                    create_pipeline: provider.create_pipeline.clone(),
                    delete_pipeline: provider.delete_pipeline.clone(),
                    repository: (provider.repository)(&central),
                    ids: Arc::clone(&provider.ids),
                    config: tenancy,
                    central,
                    migrations: provider.migrations.clone(),
                    seeder: provider.seeder.clone(),
                    bootstrappers: provider.bootstrappers.clone(),
                }))
            }
        });

        let config = app.config().section::<TenancyConfig>().clone();
        for bootstrapper in self.bootstrappers.enabled(&config) {
            bootstrapper.register(app, &config);
        }
        if let Ok(Some(mode)) = config.identification()
            && mode.is_global()
        {
            app.middleware().append(IdentifyTenant::new(mode));
        }
        app.middleware().web(|web| {
            web.append(ScopeSessions);
        });
        for feature in &self.features {
            feature.register(app, &config);
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let config = app.config();
        let tenancy_config = config.section::<TenancyConfig>();
        tenancy_config.validate()?;
        let tenancy = app.resolve::<Tenancy>().await?;
        if !laravel::db::manager()
            .connection_names()
            .contains(&tenancy.central_connection().to_owned())
        {
            return Err(laravel::Error::msg(format!(
                "the central connection `{}` isn't defined: set TENANCY_CENTRAL_CONNECTION",
                tenancy.central_connection()
            )));
        }

        let id = tenancy_config.run_tenant.trim();
        if !id.is_empty() {
            let tenant = tenancy.find_or_fail(id).await?;
            if tenancy_config.bootstraps(BootstrapperKind::Database) {
                let database = tenancy.database(&tenant)?;
                let manager = laravel::db::manager();
                manager.add_connection(database.connection.clone(), database.config.clone());
                manager.set_default_connection(database.connection.clone());
            }
            crate::tenant::context::set_process_tenant(tenant);
        }
        Ok(())
    }
}
