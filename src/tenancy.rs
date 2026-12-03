//! The tenancy service: find, create and delete tenants, and run code as one.

use std::collections::BTreeSet;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use laravel::db;
use laravel::event;
use laravel_db::db::migrations::{Migrations, Migrator};
use serde_json::{Map, Value, json};

use crate::bootstrappers::{Bootstrapper, BootstrapperRegistry, TenantScope};
use crate::config::TenancyConfig;
use crate::database::{DatabaseManagerRegistry, TenantConnections, TenantDatabase};
use crate::error::TenancyError;
use crate::events::{
    CreatingDatabase, DatabaseCreated, DatabaseDeleted, DatabaseMigrated, DatabaseSeeded,
    DeletingDatabase, DomainCreated, DomainDeleted, EndingTenancy, InitializingTenancy,
    MigratingDatabase, PendingTenantCreated, PendingTenantPulled, SeedingDatabase, TenancyEnded,
    TenancyInitialized, TenantCreated, TenantCreating, TenantDeleted, TenantDeleting,
    TenantMaintenanceModeDisabled, TenantMaintenanceModeEnabled, TenantUpdated,
};
use crate::lifecycle::{ExecutionMode, LifecycleStep};
use crate::support::TtlCache;
use crate::tenant::context;
use crate::tenant::{
    Domain, IdGenerator, Tenant, TenantRepository, keys, normalize_domain, now, validate_domain,
    validate_id,
};

/// A tenant seeder: an async function that fills a tenant's fresh database, such as a
/// `#[seeder]` function.
pub type SeederFn = Arc<dyn Fn() -> BoxFuture<'static, laravel::Result<()>> + Send + Sync>;

/// The tenancy service. Resolve it with `Inject<Tenancy>` in handlers, commands and jobs, or with
/// [`tenancy::tenancy()`](crate::tenancy) anywhere else.
///
/// ```no_run
/// use laravel::container::Inject;
/// use tenancy::{NewTenant, Tenancy};
///
/// pub async fn sign_up(tenancy: Inject<Tenancy>) -> laravel::Result<String> {
///     let tenant = tenancy
///         .create(NewTenant::with_id("acme").domain("acme.localhost").set("plan", "pro"))
///         .await?;
///
///     Ok(format!("Welcome, {}!", tenant.id))
/// }
/// ```
#[derive(Clone)]
pub struct Tenancy {
    inner: Arc<Inner>,
}

struct Inner {
    config: TenancyConfig,
    central: String,
    repository: Arc<dyn TenantRepository>,
    ids: Arc<dyn IdGenerator>,
    databases: DatabaseManagerRegistry,
    connections: TenantConnections,
    lookups: TtlCache<Option<Tenant>>,
    migrations: Migrations,
    seeder: Option<SeederFn>,
    bootstrappers: BootstrapperRegistry,
    active: Vec<Arc<dyn Bootstrapper>>,
}

impl std::fmt::Debug for Tenancy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tenancy")
            .field("central", &self.inner.central)
            .field("connections", &self.inner.connections.len())
            .finish_non_exhaustive()
    }
}

/// A tenant to create with [`Tenancy::create`].
#[derive(Debug, Clone, Default)]
pub struct NewTenant {
    id: Option<String>,
    data: Map<String, Value>,
    domains: Vec<String>,
    from_pool: bool,
}

impl NewTenant {
    /// A tenant with a generated UUIDv7 ID, taken from the pending pool when it isn't empty.
    #[must_use]
    pub fn new() -> Self {
        Self {
            from_pool: true,
            ..Self::default()
        }
    }

    /// A tenant with the given ID, such as `acme`.
    #[must_use]
    pub fn with_id(id: impl Into<String>) -> Self {
        Self {
            id: Some(id.into()),
            ..Self::default()
        }
    }

    /// Never take this tenant from the pending pool.
    #[must_use]
    pub const fn without_pool(mut self) -> Self {
        self.from_pool = false;
        self
    }

    /// Add a domain: a full hostname such as `acme.com`, or a subdomain label such as `acme`.
    #[must_use]
    pub fn domain(mut self, domain: impl Into<String>) -> Self {
        self.domains.push(domain.into());
        self
    }

    /// Set a custom attribute.
    ///
    /// # Panics
    ///
    /// Panics when `value` can't be represented as JSON.
    #[must_use]
    pub fn set(mut self, key: impl Into<String>, value: impl serde::Serialize) -> Self {
        let value = serde_json::to_value(value).expect("a tenant attribute must serialize to JSON");
        self.data.insert(key.into(), value);
        self
    }

    /// Set every attribute of a JSON object.
    #[must_use]
    pub fn data(mut self, data: Map<String, Value>) -> Self {
        self.data.extend(data);
        self
    }
}

/// How [`Tenancy::down`] puts a tenant into maintenance mode.
#[derive(Debug, Clone, Default)]
pub struct DownOptions {
    /// A secret that lets someone through: visiting any page with `?bypass=<secret>` sets a cookie
    /// that skips the maintenance page.
    pub secret: Option<String>,
    /// The message the `503` response shows.
    pub message: Option<String>,
    /// Seconds after which clients should retry, sent as `Retry-After`.
    pub retry: Option<u64>,
}

/// What the [provider](crate::TenancyServiceProvider) builds the service from.
pub(crate) struct Parts {
    pub config: TenancyConfig,
    pub central: String,
    pub repository: Arc<dyn TenantRepository>,
    pub ids: Arc<dyn IdGenerator>,
    pub databases: DatabaseManagerRegistry,
    pub migrations: Migrations,
    pub seeder: Option<SeederFn>,
    pub bootstrappers: BootstrapperRegistry,
}

impl Tenancy {
    /// Build the service. The [provider](crate::TenancyServiceProvider) does this.
    pub(crate) fn new(parts: Parts) -> Self {
        let lookups = TtlCache::new(Duration::from_secs(parts.config.resolver_cache_ttl));
        let active = parts.bootstrappers.enabled(&parts.config);
        Self {
            inner: Arc::new(Inner {
                config: parts.config,
                central: parts.central,
                repository: parts.repository,
                ids: parts.ids,
                databases: parts.databases,
                connections: TenantConnections::default(),
                lookups,
                migrations: parts.migrations,
                seeder: parts.seeder,
                bootstrappers: parts.bootstrappers,
                active,
            }),
        }
    }

    /// Where tenants and domains are stored.
    #[must_use]
    pub fn repository(&self) -> &dyn TenantRepository {
        &*self.inner.repository
    }

    /// The package's settings.
    #[must_use]
    pub fn config(&self) -> &TenancyConfig {
        &self.inner.config
    }

    /// The name of the central connection, which holds the `tenants` and `domains` tables.
    #[must_use]
    pub fn central_connection(&self) -> &str {
        &self.inner.central
    }

    /// The database managers, by driver.
    #[must_use]
    pub fn database_managers(&self) -> &DatabaseManagerRegistry {
        &self.inner.databases
    }

    /// The bootstrappers, by kind.
    #[must_use]
    pub fn bootstrappers(&self) -> &BootstrapperRegistry {
        &self.inner.bootstrappers
    }

    /// The tenant connections currently registered.
    #[must_use]
    pub fn connections(&self) -> &TenantConnections {
        &self.inner.connections
    }

    /// The tenant migrations registered with
    /// [`TenancyServiceProvider::tenant_migrations`](crate::TenancyServiceProvider::tenant_migrations).
    #[must_use]
    pub fn migrations(&self) -> &Migrations {
        &self.inner.migrations
    }

    // ---------------------------------------------------------------- finding tenants

    /// Find a tenant by ID, pending tenants included.
    ///
    /// # Errors
    ///
    /// Fails when the central database can't be read.
    pub async fn find(&self, id: &str) -> laravel::Result<Option<Tenant>> {
        if validate_id(id).is_err() {
            return Ok(None);
        }
        self.inner.repository.find(id).await
    }

    /// Find a tenant by ID, or fail with [`TenancyError::TenantNotFound`] (a `404`).
    ///
    /// # Errors
    ///
    /// Fails when the tenant doesn't exist or the central database can't be read.
    pub async fn find_or_fail(&self, id: &str) -> laravel::Result<Tenant> {
        self.find(id)
            .await?
            .ok_or_else(|| TenancyError::TenantNotFound(id.to_owned()).into())
    }

    /// Find a tenant by ID through the resolver cache (`TENANCY_RESOLVER_CACHE_TTL`).
    ///
    /// # Errors
    ///
    /// Fails when the central database can't be read.
    pub async fn find_cached(&self, id: &str) -> laravel::Result<Option<Tenant>> {
        let key = format!("id:{id}");
        if let Some(found) = self.cached(&key) {
            return Ok(found);
        }
        let found = self.find(id).await?;
        self.remember(key, found.clone());
        Ok(found)
    }

    /// Every tenant that isn't waiting in the pending pool, oldest first.
    ///
    /// # Errors
    ///
    /// Fails when the central database can't be read.
    pub async fn all(&self) -> laravel::Result<Vec<Tenant>> {
        Ok(self
            .all_with_pending()
            .await?
            .into_iter()
            .filter(|tenant| !tenant.is_pending())
            .collect())
    }

    /// The tenants waiting in the pending pool, oldest first.
    ///
    /// # Errors
    ///
    /// Fails when the central database can't be read.
    pub async fn pending(&self) -> laravel::Result<Vec<Tenant>> {
        Ok(self
            .all_with_pending()
            .await?
            .into_iter()
            .filter(Tenant::is_pending)
            .collect())
    }

    /// Every tenant, pending ones included, oldest first.
    ///
    /// # Errors
    ///
    /// Fails when the central database can't be read.
    pub async fn all_with_pending(&self) -> laravel::Result<Vec<Tenant>> {
        self.inner.repository.all().await
    }

    /// The tenants with the given IDs, or every tenant when `ids` is empty.
    ///
    /// # Errors
    ///
    /// Fails with [`TenancyError::TenantNotFound`] when one of the IDs doesn't exist.
    pub async fn select(&self, ids: &[String]) -> laravel::Result<Vec<Tenant>> {
        if ids.is_empty() {
            return self.all().await;
        }
        let mut tenants = Vec::with_capacity(ids.len());
        for id in ids {
            tenants.push(self.find_or_fail(id.trim()).await?);
        }
        Ok(tenants)
    }

    /// A tenant's domains.
    ///
    /// # Errors
    ///
    /// Fails when the central database can't be read.
    pub async fn domains(&self, tenant_id: &str) -> laravel::Result<Vec<Domain>> {
        self.inner.repository.domains(Some(tenant_id)).await
    }

    /// Every domain of every tenant.
    ///
    /// # Errors
    ///
    /// Fails when the central database can't be read.
    pub async fn all_domains(&self) -> laravel::Result<Vec<Domain>> {
        self.inner.repository.domains(None).await
    }

    /// Find the tenant a domain belongs to. `domain` is a full hostname or a subdomain label, as
    /// stored; use [`identify`](crate::identification) to match a request's host.
    ///
    /// Lookups go through the resolver cache when `TENANCY_RESOLVER_CACHE_TTL` is above `0`.
    ///
    /// # Errors
    ///
    /// Fails when the central database can't be read.
    pub async fn find_by_domain(&self, domain: &str) -> laravel::Result<Option<Tenant>> {
        let domain = normalize_domain(domain);
        let key = format!("domain:{domain}");
        if let Some(found) = self.cached(&key) {
            return Ok(found);
        }
        let found = self.inner.repository.find_by_domain(&domain).await?;
        self.remember(key, found.clone());
        Ok(found)
    }

    fn cached(&self, key: &str) -> Option<Option<Tenant>> {
        self.inner.lookups.get(key)
    }

    fn remember(&self, key: String, tenant: Option<Tenant>) {
        self.inner.lookups.put(key, tenant);
    }

    /// Forget every cached lookup. Creating, updating and deleting tenants and domains does this
    /// for you, in this process.
    pub fn forget_lookups(&self) {
        self.inner.lookups.clear();
        self.inner.repository.flush();
    }

    // ---------------------------------------------------------------- creating and changing tenants

    /// Create a tenant with its domains, then create, migrate and seed its database as configured.
    ///
    /// When `new` has no ID and the pending pool isn't empty, a pending tenant is taken from the
    /// pool instead, so sign-ups don't wait for a database to be created.
    ///
    /// If setting up the database fails, the tenant is removed again and the error returned.
    ///
    /// # Errors
    ///
    /// Fails with [`TenancyError::InvalidTenantId`], [`TenancyError::TenantAlreadyExists`] or
    /// [`TenancyError::DomainTaken`], or when a database step fails.
    pub async fn create(&self, new: NewTenant) -> laravel::Result<Tenant> {
        if new.id.is_none()
            && new.from_pool
            && let Some(tenant) = self.pull_pending(new.data.clone(), &new.domains).await?
        {
            return Ok(tenant);
        }

        let tenant = self.store(new.id, new.data, &new.domains).await?;

        if self.inner.config.lifecycle_mode() == ExecutionMode::Queued {
            crate::lifecycle::set_up_tenant::dispatch(&tenant).await?;
            return Ok(tenant);
        }

        if let Err(error) = self.set_up(&tenant).await {
            tracing::error!(tenant = %tenant.id, %error, "Setting up the tenant failed, so it was removed again");
            if let Err(cleanup) = self.remove(&tenant).await {
                tracing::error!(tenant = %tenant.id, error = %cleanup, "Removing the tenant failed");
            }
            return Err(error);
        }
        Ok(tenant)
    }

    /// Insert the tenant and its domains, dispatching the creation events.
    async fn store(
        &self,
        id: Option<String>,
        data: Map<String, Value>,
        domains: &[String],
    ) -> laravel::Result<Tenant> {
        let id = id.unwrap_or_else(|| self.inner.ids.generate());
        validate_id(&id)?;
        let domains: Vec<String> = domains
            .iter()
            .map(|domain| normalize_domain(domain))
            .collect();
        for domain in &domains {
            validate_domain(domain)?;
        }
        if self.find(&id).await?.is_some() {
            return Err(TenancyError::TenantAlreadyExists(id).into());
        }
        for domain in &domains {
            if self.inner.repository.find_domain(domain).await?.is_some() {
                return Err(TenancyError::DomainTaken(domain.clone()).into());
            }
        }

        let mut tenant = Tenant::new(id);
        tenant.data = data;
        let now = now();
        tenant.created_at = Some(now);
        tenant.updated_at = Some(now);

        event::dispatch(TenantCreating {
            tenant: tenant.clone(),
        })
        .await?;

        let created = self.inner.repository.insert(&tenant, &domains).await?;

        self.forget_lookups();
        event::dispatch(TenantCreated {
            tenant: tenant.clone(),
        })
        .await?;
        for domain in created {
            event::dispatch(DomainCreated { domain }).await?;
        }
        Ok(tenant)
    }

    /// Save a tenant's attributes.
    ///
    /// # Errors
    ///
    /// Fails when the tenant doesn't exist or the central database can't be written.
    pub async fn update(&self, tenant: &Tenant) -> laravel::Result<Tenant> {
        let mut tenant = tenant.clone();
        tenant.updated_at = Some(now());
        if !self.inner.repository.update(&tenant).await? {
            return Err(TenancyError::TenantNotFound(tenant.id).into());
        }
        self.forget_lookups();
        event::dispatch(TenantUpdated {
            tenant: tenant.clone(),
        })
        .await?;
        Ok(tenant)
    }

    /// Delete a tenant: its database (unless `TENANCY_DELETE_DATABASE=false` or the tenant manages
    /// its own), its domains, and its row.
    ///
    /// # Errors
    ///
    /// Fails when the tenant doesn't exist, or a step fails.
    pub async fn delete(&self, id: &str) -> laravel::Result<()> {
        let tenant = self.find_or_fail(id).await?;
        event::dispatch(TenantDeleting {
            tenant: tenant.clone(),
        })
        .await?;
        self.tear_down(&tenant).await?;
        self.remove(&tenant).await?;
        event::dispatch(TenantDeleted { tenant }).await?;
        Ok(())
    }

    /// Delete the tenant's domains and row, without touching its database.
    async fn remove(&self, tenant: &Tenant) -> laravel::Result<()> {
        let domains = self.inner.repository.delete(&tenant.id).await?;
        self.forget_lookups();
        for domain in domains {
            event::dispatch(DomainDeleted { domain }).await?;
        }
        Ok(())
    }

    /// Add a domain to a tenant.
    ///
    /// # Errors
    ///
    /// Fails with [`TenancyError::DomainTaken`] when another tenant has the domain.
    pub async fn add_domain(&self, tenant_id: &str, domain: &str) -> laravel::Result<Domain> {
        let tenant = self.find_or_fail(tenant_id).await?;
        let domain = normalize_domain(domain);
        validate_domain(&domain)?;
        if self.inner.repository.find_domain(&domain).await?.is_some() {
            return Err(TenancyError::DomainTaken(domain).into());
        }
        let created = self
            .inner
            .repository
            .add_domain(&tenant.id, &domain)
            .await?;
        self.forget_lookups();
        event::dispatch(DomainCreated {
            domain: created.clone(),
        })
        .await?;
        Ok(created)
    }

    /// Remove a domain. Returns whether it existed.
    ///
    /// # Errors
    ///
    /// Fails when the central database can't be written.
    pub async fn remove_domain(&self, domain: &str) -> laravel::Result<bool> {
        let domain = normalize_domain(domain);
        let Some(found) = self.inner.repository.remove_domain(&domain).await? else {
            return Ok(false);
        };
        self.forget_lookups();
        event::dispatch(DomainDeleted { domain: found }).await?;
        Ok(true)
    }

    // ---------------------------------------------------------------- the lifecycle

    /// The tenant's database: its name, connection and how it's kept apart.
    ///
    /// # Errors
    ///
    /// Fails when the template connection doesn't exist, or a name isn't safe.
    pub fn database(&self, tenant: &Tenant) -> laravel::Result<TenantDatabase> {
        TenantDatabase::plan(
            tenant,
            &self.inner.config,
            &self.inner.central,
            &self.inner.databases,
        )
    }

    /// Run the create pipeline for a stored tenant: create its database, migrate it and seed it,
    /// each step as configured. [`create`](Self::create) calls this.
    ///
    /// # Errors
    ///
    /// Fails when a step fails.
    pub async fn set_up(&self, tenant: &Tenant) -> laravel::Result<()> {
        let config = &self.inner.config;
        if config.runs(LifecycleStep::CreateDatabase) && tenant.manages_database() {
            let database = self.database(tenant)?;
            event::dispatch(CreatingDatabase {
                tenant: tenant.clone(),
            })
            .await?;
            if !database.exists().await? {
                database.create().await?;
            }
            event::dispatch(DatabaseCreated {
                tenant: tenant.clone(),
            })
            .await?;
        }
        if config.runs(LifecycleStep::MigrateDatabase) {
            self.migrate(tenant).await?;
        }
        if config.runs(LifecycleStep::SeedDatabase) {
            self.seed(tenant).await?;
        }
        Ok(())
    }

    /// Run the delete pipeline's database step: drop the tenant's database, unless
    /// `TENANCY_DELETE_DATABASE=false` or the tenant manages its own.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be dropped.
    pub async fn tear_down(&self, tenant: &Tenant) -> laravel::Result<()> {
        let database = self.database(tenant)?;
        self.inner.connections.forget(&database.connection);
        if self.inner.config.runs(LifecycleStep::DeleteDatabase) && tenant.manages_database() {
            event::dispatch(DeletingDatabase {
                tenant: tenant.clone(),
            })
            .await?;
            database.delete().await?;
            event::dispatch(DatabaseDeleted {
                tenant: tenant.clone(),
            })
            .await?;
        }
        Ok(())
    }

    /// Run the tenant migrations that haven't run on the tenant's database. Returns how many ran.
    ///
    /// # Errors
    ///
    /// Fails when a migration fails.
    pub async fn migrate(&self, tenant: &Tenant) -> laravel::Result<usize> {
        event::dispatch(MigratingDatabase {
            tenant: tenant.clone(),
        })
        .await?;
        let ran = self
            .run_quietly(tenant, async {
                let migrator = Migrator {
                    connection: db::default_connection()?,
                    migrations: &self.inner.migrations,
                };
                migrator
                    .migrate(|name| tracing::debug!(migration = name, "Migrating the tenant"))
                    .await
            })
            .await??;
        event::dispatch(DatabaseMigrated {
            tenant: tenant.clone(),
        })
        .await?;
        Ok(ran)
    }

    /// Drop every table in the tenant's database, then run every tenant migration.
    ///
    /// # Errors
    ///
    /// Fails when dropping or a migration fails.
    pub async fn migrate_fresh(&self, tenant: &Tenant) -> laravel::Result<usize> {
        self.run_quietly(tenant, async {
            let connection = db::default_connection()?;
            laravel_db::db::migrations::database::drop_all(&connection).await
        })
        .await??;
        self.migrate(tenant).await
    }

    /// Run the tenant seeder on the tenant's database.
    ///
    /// # Errors
    ///
    /// Fails when no tenant seeder is registered, or the seeder fails.
    pub async fn seed(&self, tenant: &Tenant) -> laravel::Result<()> {
        let Some(seeder) = self.inner.seeder.clone() else {
            return Err(laravel::Error::msg(
                "no tenant seeder is registered: call `tenant_seeder` on the TenancyServiceProvider",
            ));
        };
        event::dispatch(SeedingDatabase {
            tenant: tenant.clone(),
        })
        .await?;
        self.run(tenant, async move {
            laravel_db::db::seeders::run(seeder(), BTreeSet::new(), None)
                .await
                .map(|_| ())
        })
        .await??;
        event::dispatch(DatabaseSeeded {
            tenant: tenant.clone(),
        })
        .await?;
        Ok(())
    }

    // ---------------------------------------------------------------- running code as a tenant

    /// Run `future` as `tenant`: everything inside it uses the tenant's database, cache prefix,
    /// files and queue context. When it finishes, the previous tenant (or the central app) is
    /// active again.
    ///
    /// ```no_run
    /// # async fn example(tenancy: &tenancy::Tenancy, tenant: &tenancy::Tenant) -> laravel::Result<()> {
    /// let posts: i64 = tenancy
    ///     .run(tenant, async { laravel::db::query!("SELECT COUNT(*) FROM posts").scalar().await })
    ///     .await??
    ///     .unwrap_or(0);
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    ///
    /// Fails when the tenant's connection can't be prepared or a bootstrapper fails. The future's
    /// own output is returned inside the `Ok`.
    pub async fn run<F: Future>(&self, tenant: &Tenant, future: F) -> laravel::Result<F::Output> {
        self.scoped(Arc::new(tenant.clone()), future, true, true)
            .await
    }

    /// [`run`](Self::run) the tenant with the given ID.
    ///
    /// # Errors
    ///
    /// Fails when the tenant doesn't exist, or as [`run`](Self::run) does.
    pub async fn run_by_id<F: Future>(&self, id: &str, future: F) -> laravel::Result<F::Output> {
        let tenant = self.find_or_fail(id).await?;
        self.run(&tenant, future).await
    }

    /// Run `future` as the tenant without dispatching the initialization events, for the package's
    /// own maintenance work.
    async fn run_quietly<F: Future>(
        &self,
        tenant: &Tenant,
        future: F,
    ) -> laravel::Result<F::Output> {
        self.scoped(Arc::new(tenant.clone()), future, false, true)
            .await
    }

    /// Run `future` for each tenant in turn, as that tenant. `ids` selects the tenants; an empty
    /// slice means every tenant. Returns each tenant's result.
    ///
    /// # Errors
    ///
    /// Fails when a selected tenant doesn't exist. A tenant whose closure fails doesn't stop the
    /// others: its error is in the returned list.
    pub async fn run_for_each<T, F, Fut>(
        &self,
        ids: &[String],
        mut callback: F,
    ) -> laravel::Result<Vec<(Tenant, laravel::Result<T>)>>
    where
        F: FnMut(Tenant) -> Fut,
        Fut: Future<Output = laravel::Result<T>>,
    {
        let mut results = Vec::new();
        for tenant in self.select(ids).await? {
            let output = match Box::pin(self.run(&tenant, callback(tenant.clone()))).await {
                Ok(output) => output,
                Err(error) => Err(error),
            };
            results.push((tenant, output));
        }
        Ok(results)
    }

    /// Run `future` in the central application, even while a tenant is active: it uses the
    /// central connection and no tenant prefix.
    ///
    /// ```no_run
    /// # async fn example(tenancy: &tenancy::Tenancy) -> laravel::Result<()> {
    /// let tenants: Option<i64> = tenancy
    ///     .central(async { laravel::db::query!("SELECT COUNT(*) FROM tenants").scalar().await })
    ///     .await?;
    /// # Ok(()) }
    /// ```
    pub async fn central<F: Future>(&self, future: F) -> F::Output {
        let previous = context::set_context_values(None, true);
        let output = context::scope(
            None,
            db::using_connection(self.inner.central.clone(), future),
        )
        .await;
        context::restore_context_values(previous);
        output
    }

    /// The heart of tenancy: bootstrap, run, revert.
    pub(crate) async fn scoped<F: Future>(
        &self,
        tenant: Arc<Tenant>,
        future: F,
        events: bool,
        set_context: bool,
    ) -> laravel::Result<F::Output> {
        if events {
            event::dispatch(InitializingTenancy {
                tenant: (*tenant).clone(),
            })
            .await?;
        }

        let mut scope = TenantScope::new(self.clone(), Arc::clone(&tenant));
        let mut booted = Vec::new();
        for bootstrapper in &self.inner.active {
            if let Err(error) = bootstrapper.bootstrap(&mut scope).await {
                revert(&booted, &tenant).await;
                return Err(
                    error.context(format!("the `{}` bootstrapper failed", bootstrapper.name()))
                );
            }
            booted.push(Arc::clone(bootstrapper));
        }
        let applied = scope.finish();

        let previous = if set_context {
            context::set_context_values(Some(&tenant), applied.propagate)
        } else {
            None
        };

        let inner_tenant = Arc::clone(&tenant);
        let body = async move {
            if events {
                event::dispatch(TenancyInitialized {
                    tenant: (*inner_tenant).clone(),
                })
                .await?;
            }
            let output = future.await;
            if events
                && let Err(error) = event::dispatch(EndingTenancy {
                    tenant: (*inner_tenant).clone(),
                })
                .await
            {
                laravel::report(error);
            }
            Ok::<_, laravel::Error>(output)
        };
        let body = Box::pin(with_connection(
            applied.connection,
            instrumented(applied.span, body),
        ));
        let output = context::scope(Some(Arc::clone(&tenant)), body).await;

        revert(&booted, &tenant).await;
        context::restore_context_values(previous);
        drop(applied.guards);
        if events
            && let Err(error) = event::dispatch(TenancyEnded {
                tenant: (*tenant).clone(),
            })
            .await
        {
            laravel::report(error);
        }
        output
    }

    // ---------------------------------------------------------------- maintenance mode

    /// Put a tenant into maintenance mode: its requests get a `503` until [`up`](Self::up).
    ///
    /// # Errors
    ///
    /// Fails when the tenant doesn't exist.
    pub async fn down(&self, id: &str, options: DownOptions) -> laravel::Result<Tenant> {
        let mut tenant = self.find_or_fail(id).await?;
        tenant.set(
            keys::MAINTENANCE,
            json!({
                "since": now().to_string(),
                "secret": options.secret,
                "message": options.message,
                "retry": options.retry,
            }),
        );
        let tenant = self.update(&tenant).await?;
        event::dispatch(TenantMaintenanceModeEnabled {
            tenant: tenant.clone(),
        })
        .await?;
        Ok(tenant)
    }

    /// Bring a tenant out of maintenance mode.
    ///
    /// # Errors
    ///
    /// Fails when the tenant doesn't exist.
    pub async fn up(&self, id: &str) -> laravel::Result<Tenant> {
        let mut tenant = self.find_or_fail(id).await?;
        tenant.forget(keys::MAINTENANCE);
        let tenant = self.update(&tenant).await?;
        event::dispatch(TenantMaintenanceModeDisabled {
            tenant: tenant.clone(),
        })
        .await?;
        Ok(tenant)
    }

    // ---------------------------------------------------------------- the pending pool

    /// Create `count` tenants into the pending pool, with their databases ready, so later sign-ups
    /// take one instead of waiting for a database.
    ///
    /// # Errors
    ///
    /// Fails when creating a tenant fails.
    pub async fn create_pending(&self, count: usize) -> laravel::Result<Vec<Tenant>> {
        let mut created = Vec::with_capacity(count);
        for _ in 0..count {
            let mut data = Map::new();
            data.insert(
                keys::PENDING_SINCE.to_owned(),
                Value::String(now().to_string()),
            );
            let tenant = self.store(None, data, &[]).await?;
            if let Err(error) = self.set_up(&tenant).await {
                let _ = self.remove(&tenant).await;
                return Err(error);
            }
            event::dispatch(PendingTenantCreated {
                tenant: tenant.clone(),
            })
            .await?;
            created.push(tenant);
        }
        Ok(created)
    }

    /// Take the oldest tenant from the pending pool, give it `data` and `domains`, and return it.
    /// Returns `None` when the pool is empty.
    ///
    /// A cache lock makes sure two sign-ups never take the same tenant.
    ///
    /// # Errors
    ///
    /// Fails when a domain is taken or the central database can't be written.
    pub async fn pull_pending(
        &self,
        data: Map<String, Value>,
        domains: &[String],
    ) -> laravel::Result<Option<Tenant>> {
        let domains: Vec<String> = domains
            .iter()
            .map(|domain| normalize_domain(domain))
            .collect();
        for domain in &domains {
            validate_domain(domain)?;
            if self.inner.repository.find_domain(domain).await?.is_some() {
                return Err(TenancyError::DomainTaken(domain.clone()).into());
            }
        }

        for candidate in self.pending().await? {
            let lock = laravel::cache::lock(
                &format!("tenancy:pending:{}", candidate.id),
                Duration::from_secs(30),
            )?;
            if !lock.acquire().await? {
                continue;
            }
            let claimed = async {
                let Some(mut tenant) = self.find(&candidate.id).await? else {
                    return Ok(None);
                };
                if !tenant.is_pending() {
                    return Ok(None);
                }
                tenant.forget(keys::PENDING_SINCE);
                tenant.data.extend(data.clone());
                let tenant = self.update(&tenant).await?;
                for domain in &domains {
                    let created = self.inner.repository.add_domain(&tenant.id, domain).await?;
                    event::dispatch(DomainCreated { domain: created }).await?;
                }
                self.forget_lookups();
                event::dispatch(PendingTenantPulled {
                    tenant: tenant.clone(),
                })
                .await?;
                Ok::<_, laravel::Error>(Some(tenant))
            }
            .await;
            let _ = lock.release().await;
            if let Some(tenant) = claimed? {
                return Ok(Some(tenant));
            }
        }
        Ok(None)
    }

    /// Delete every tenant in the pending pool, with their databases. Returns how many.
    ///
    /// # Errors
    ///
    /// Fails when deleting a tenant fails.
    pub async fn clear_pending(&self) -> laravel::Result<usize> {
        let pending = self.pending().await?;
        for tenant in &pending {
            self.delete(&tenant.id).await?;
        }
        Ok(pending.len())
    }
}

/// Run `future` with `connection` as its default database connection, if there is one.
async fn with_connection<F: Future>(connection: Option<String>, future: F) -> F::Output {
    match connection {
        Some(connection) => db::using_connection(connection, future).await,
        None => future.await,
    }
}

/// Run `future` inside `span`, if there is one.
async fn instrumented<F: Future>(span: Option<tracing::Span>, future: F) -> F::Output {
    use tracing::Instrument;
    match span {
        Some(span) => future.instrument(span).await,
        None => future.await,
    }
}

async fn revert(booted: &[Arc<dyn Bootstrapper>], tenant: &Tenant) {
    for bootstrapper in booted.iter().rev() {
        if let Err(error) = bootstrapper.revert(tenant).await {
            laravel::report(error.context(format!(
                "reverting the `{}` bootstrapper failed",
                bootstrapper.name()
            )));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_tenants_build_up() {
        let new = NewTenant::with_id("acme")
            .domain("acme.com")
            .set("plan", "pro");
        assert_eq!(new.id.as_deref(), Some("acme"));
        assert_eq!(new.domains, ["acme.com"]);
        assert_eq!(new.data.get("plan"), Some(&json!("pro")));
        assert!(!new.from_pool);
        assert!(NewTenant::new().from_pool);
        assert!(!NewTenant::new().without_pool().from_pool);
    }
}
