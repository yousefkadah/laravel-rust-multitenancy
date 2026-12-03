//! The service provider that installs tenancy into an application.

use std::future::Future;
use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use laravel_db::db::migrations::Migrations;

use crate::bootstrappers::{Bootstrapper, BootstrapperKind};
use crate::cache::{STORE, TenantCacheSettings, TenantStore};
use crate::config::TenancyConfig;
use crate::database::{DatabaseDriver, DatabaseManager, DatabaseManagerRegistry};
use crate::identification::{IdentifyTenant, ScopeSessions};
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
    bootstrappers: Vec<Arc<dyn Bootstrapper>>,
    repository: RepositoryFactory,
    ids: Arc<dyn IdGenerator>,
    database_managers: Vec<(DatabaseDriver, Arc<dyn DatabaseManager>)>,
}

impl Default for TenancyServiceProvider {
    fn default() -> Self {
        Self {
            migrations: Migrations::default(),
            seeder: None,
            bootstrappers: Vec::new(),
            repository: Arc::new(|central| Arc::new(DatabaseTenantRepository::new(central))),
            ids: Arc::new(UuidV7Generator),
            database_managers: Vec::new(),
        }
    }
}

impl std::fmt::Debug for TenancyServiceProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TenancyServiceProvider")
            .field("seeder", &self.seeder.is_some())
            .field(
                "bootstrappers",
                &self
                    .bootstrappers
                    .iter()
                    .map(|b| b.name())
                    .collect::<Vec<_>>(),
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

    /// Add a [`Bootstrapper`] of your own.
    #[must_use]
    pub fn bootstrapper(mut self, bootstrapper: impl Bootstrapper) -> Self {
        self.bootstrappers.push(Arc::new(bootstrapper));
        self
    }
}

/// The central connection's name.
fn central_name(tenancy: &TenancyConfig, config: &Config) -> String {
    if tenancy.central_connection.trim().is_empty() {
        config.database.default.clone()
    } else {
        tenancy.central_connection.trim().to_owned()
    }
}

/// Keep the framework's own tables (queued jobs, failed jobs, batches, database sessions and
/// cache, workflows) on the central connection: otherwise a job dispatched inside a tenant would
/// land in the tenant's `jobs` table, where no worker looks.
fn pin_infrastructure(config: &mut Config, central: &str) {
    use laravel::config::cache::StoreConfig as CacheStore;
    use laravel::config::queue::{ConnectionConfig as QueueConnection, FailedJobs};
    use laravel::config::session::Driver as SessionDriver;
    use laravel::config::workflow::StoreConfig as WorkflowStore;

    let pin = |connection: &mut Option<String>| {
        if connection.is_none() {
            *connection = Some(central.to_owned());
        }
    };
    for connection in config.queue.connections.values_mut() {
        if let QueueConnection::Database(queue) = connection {
            pin(&mut queue.connection);
        }
    }
    if let FailedJobs::Database(failed) = &mut config.queue.failed {
        pin(&mut failed.connection);
    }
    pin(&mut config.queue.batches.connection);
    if config.session.driver == SessionDriver::Database {
        pin(&mut config.session.connection);
    }
    for store in config.cache.stores.values_mut() {
        if let CacheStore::Database(store) = store {
            pin(&mut store.connection);
            pin(&mut store.lock_connection);
        }
    }
    for store in config.workflow.stores.values_mut() {
        if let WorkflowStore::Database(store) = store {
            pin(&mut store.connection);
        }
    }
}

impl ServiceProvider for TenancyServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
        let tenancy = config.section::<TenancyConfig>().clone();
        let central = central_name(&tenancy, config);
        pin_infrastructure(config, &central);
        if tenancy.bootstraps(BootstrapperKind::Cache) && tenancy.cache_wrap_default {
            crate::cache::wrap_default(config);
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
                let central = central_name(&tenancy, config);
                let mut databases =
                    DatabaseManagerRegistry::with_defaults(tenancy.postgres_mode()?);
                for (driver, manager) in &provider.database_managers {
                    databases.insert(*driver, Arc::clone(manager));
                }
                Ok(Tenancy::new(Parts {
                    databases,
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

        app.cache().extend(STORE, |_app, definition| async move {
            let inner = definition
                .settings::<TenantCacheSettings>()
                .map(|settings| settings.inner.clone())?;
            Ok(TenantStore::new(inner))
        });

        let config = app.config().section::<TenancyConfig>().clone();
        if let Ok(Some(mode)) = config.identification()
            && mode.is_global()
        {
            app.middleware().append(IdentifyTenant::new(mode));
        }
        app.middleware().web(|web| {
            web.append(ScopeSessions);
        });
        crate::features::register(app, &config);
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
