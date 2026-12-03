//! The [`DatabaseManager`] trait and the registry that picks one per driver.

use std::collections::BTreeMap;
use std::sync::Arc;

use futures_util::future::BoxFuture;

use super::{
    DatabaseDriver, MySqlDatabaseManager, PostgresDatabaseManager, PostgresMode,
    SqliteDatabaseManager, TenantDatabase,
};
use crate::config::TenancyConfig;
use crate::tenant::Tenant;

/// Creates, finds and drops tenant databases on one kind of server, and points a tenant's
/// connection at its database.
///
/// The built-in managers cover SQLite, PostgreSQL (database or schema per tenant), MySQL and
/// MariaDB. To change how one driver works, such as creating PostgreSQL databases from a
/// template, implement the trait and register it for the driver with
/// [`TenancyServiceProvider::database_manager`](crate::TenancyServiceProvider::database_manager).
///
/// Names reach a manager already checked with
/// [`validate_database_name`](super::validate_database_name); quote them with
/// [`DatabaseDriver::quote`] before putting them into SQL.
pub trait DatabaseManager: Send + Sync + 'static {
    /// The suffix tenant database names get when `TENANCY_DB_SUFFIX` is empty, such as
    /// `.sqlite`.
    fn default_suffix(&self) -> &'static str {
        ""
    }

    /// Whether tenant database names are file names, which may contain `.`.
    fn names_are_files(&self) -> bool {
        false
    }

    /// Point `database.config`, a copy of the template connection, at the tenant's database,
    /// and set `database.path` for file databases.
    ///
    /// # Errors
    ///
    /// Fails when the template connection can't be changed into the tenant's.
    fn prepare(
        &self,
        database: &mut TenantDatabase,
        tenant: &Tenant,
        config: &TenancyConfig,
    ) -> laravel::Result<()>;

    /// Whether the tenant's database exists.
    fn exists<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<bool>>;

    /// Create the tenant's database.
    fn create<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<()>>;

    /// Drop the tenant's database. Dropping one that doesn't exist succeeds.
    fn delete<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<()>>;
}

/// The database managers by driver.
#[derive(Clone, Default)]
pub struct DatabaseManagerRegistry {
    managers: BTreeMap<DatabaseDriver, Arc<dyn DatabaseManager>>,
}

impl std::fmt::Debug for DatabaseManagerRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.managers.keys()).finish()
    }
}

impl DatabaseManagerRegistry {
    /// The built-in managers, with PostgreSQL in `postgres_mode`.
    #[must_use]
    pub fn with_defaults(postgres_mode: PostgresMode) -> Self {
        let mut registry = Self::default();
        registry
            .register(DatabaseDriver::Sqlite, SqliteDatabaseManager)
            .register(
                DatabaseDriver::Postgres,
                PostgresDatabaseManager::new(postgres_mode),
            )
            .register(
                DatabaseDriver::MySql,
                MySqlDatabaseManager::new(DatabaseDriver::MySql),
            )
            .register(
                DatabaseDriver::MariaDb,
                MySqlDatabaseManager::new(DatabaseDriver::MariaDb),
            );
        registry
    }

    /// Use `manager` for `driver`, replacing the one registered before.
    pub fn register(&mut self, driver: DatabaseDriver, manager: impl DatabaseManager) -> &mut Self {
        self.insert(driver, Arc::new(manager))
    }

    /// [`register`](Self::register) a shared manager.
    pub fn insert(
        &mut self,
        driver: DatabaseDriver,
        manager: Arc<dyn DatabaseManager>,
    ) -> &mut Self {
        self.managers.insert(driver, manager);
        self
    }

    /// The manager for `driver`.
    #[must_use]
    pub fn get(&self, driver: DatabaseDriver) -> Option<&Arc<dyn DatabaseManager>> {
        self.managers.get(&driver)
    }

    /// The drivers that have a manager.
    pub fn drivers(&self) -> impl Iterator<Item = DatabaseDriver> + '_ {
        self.managers.keys().copied()
    }
}
