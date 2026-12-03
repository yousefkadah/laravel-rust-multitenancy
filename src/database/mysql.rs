//! MySQL and MariaDB: a database per tenant.

use futures_util::future::BoxFuture;
use laravel::db;

use super::{DatabaseDriver, DatabaseManager, TenantDatabase, source};
use crate::config::TenancyConfig;
use crate::tenant::Tenant;

/// Keeps each tenant in its own MySQL or MariaDB database, created with `utf8mb4`.
#[derive(Debug, Clone, Copy)]
pub struct MySqlDatabaseManager {
    driver: DatabaseDriver,
}

impl MySqlDatabaseManager {
    /// A manager for MySQL or MariaDB.
    #[must_use]
    pub const fn new(driver: DatabaseDriver) -> Self {
        Self { driver }
    }
}

impl Default for MySqlDatabaseManager {
    fn default() -> Self {
        Self::new(DatabaseDriver::MySql)
    }
}

impl DatabaseManager for MySqlDatabaseManager {
    fn prepare(
        &self,
        database: &mut TenantDatabase,
        tenant: &Tenant,
        _config: &TenancyConfig,
    ) -> laravel::Result<()> {
        database.config.source =
            source::with_database(&database.config.source, &database.name, tenant)?;
        Ok(())
    }

    fn exists<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            let admin = database.admin_connection()?;
            let name = &database.name;
            let found = db::query!(
                admin,
                "SELECT SCHEMA_NAME FROM information_schema.SCHEMATA WHERE SCHEMA_NAME = {name}"
            )
            .select_one()
            .await;
            admin.close().await;
            Ok(found?.is_some())
        })
    }

    fn create<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(database.admin_statement(format!(
            "CREATE DATABASE {} CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci",
            self.driver.quote(&database.name)
        )))
    }

    fn delete<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(database.admin_statement(format!(
            "DROP DATABASE IF EXISTS {}",
            self.driver.quote(&database.name)
        )))
    }
}
