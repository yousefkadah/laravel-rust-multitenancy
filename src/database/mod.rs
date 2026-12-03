//! Tenant databases: naming them, connecting to them, and creating and dropping them.
//!
//! A tenant's connection copies a *template* connection (the central one unless
//! `TENANCY_DB_TEMPLATE_CONNECTION` or the tenant's `tenancy_db_connection` names another), and
//! the template's [`DatabaseDriver`] picks the [`DatabaseManager`] that changes only what makes
//! it the tenant's:
//!
//! | Driver | Manager | Tenant database |
//! | --- | --- | --- |
//! | SQLite | [`SqliteDatabaseManager`] | The file `<sqlite dir>/<prefix><id><suffix>`, `.sqlite` by default |
//! | PostgreSQL, `database` mode | [`PostgresDatabaseManager`] | The database `<prefix><id><suffix>` on the same server |
//! | PostgreSQL, `schema` mode | [`PostgresDatabaseManager`] | The schema `<prefix><id><suffix>` in the central database, through `search_path` |
//! | MySQL, MariaDB | [`MySqlDatabaseManager`] | The database `<prefix><id><suffix>` on the same server |
//!
//! Every name is checked against `[A-Za-z0-9_-]` (plus `.` for SQLite files) before it reaches
//! SQL, and identifiers are quoted, so a tenant ID can never inject SQL.

mod connections;
mod driver;
mod manager;
mod mysql;
mod postgres;
mod source;
mod sqlite;

use std::path::PathBuf;
use std::sync::Arc;

use laravel::config::database::ConnectionConfig;
use laravel::db::{self, AnyConnection, sqlx::AssertSqlSafe};

pub use connections::{ConnectionLease, TenantConnections};
pub use driver::DatabaseDriver;
pub use manager::{DatabaseManager, DatabaseManagerRegistry};
pub use mysql::MySqlDatabaseManager;
pub use postgres::{PostgresDatabaseManager, PostgresMode};
pub use sqlite::SqliteDatabaseManager;

use crate::config::TenancyConfig;
use crate::error::TenancyError;
use crate::tenant::{Tenant, keys, validate_id};

/// Everything needed to connect to, create and drop one tenant's database.
#[derive(Clone)]
pub struct TenantDatabase {
    /// The tenant's ID.
    pub tenant_id: String,
    /// The connection name registered for the tenant, `tenant:<id>`.
    pub connection: String,
    /// The database, schema or file name.
    pub name: String,
    /// The driver of the template connection.
    pub driver: DatabaseDriver,
    /// The tenant's connection.
    pub config: ConnectionConfig,
    /// The template's connection, which creates and drops tenant databases.
    pub admin: ConnectionConfig,
    /// The database file, for drivers whose databases are files.
    pub path: Option<PathBuf>,
    manager: Arc<dyn DatabaseManager>,
}

impl std::fmt::Debug for TenantDatabase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TenantDatabase")
            .field("tenant_id", &self.tenant_id)
            .field("connection", &self.connection)
            .field("name", &self.name)
            .field("driver", &self.driver)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

/// The connection name for a tenant.
#[must_use]
pub fn connection_name(tenant_id: &str) -> String {
    format!("tenant:{tenant_id}")
}

impl TenantDatabase {
    /// Work out the tenant's database from the tenant, the settings and the template connection.
    ///
    /// # Errors
    ///
    /// Fails when the template connection isn't defined, no manager is registered for its
    /// driver, or the derived name isn't safe.
    pub fn plan(
        tenant: &Tenant,
        config: &TenancyConfig,
        central: &str,
        managers: &DatabaseManagerRegistry,
    ) -> laravel::Result<Self> {
        validate_id(&tenant.id)?;
        let connections = db::manager();
        let template_name = tenant
            .get_str(keys::DB_CONNECTION)
            .map(str::to_owned)
            .or_else(|| {
                (!config.db_template_connection.is_empty())
                    .then(|| config.db_template_connection.clone())
            })
            .unwrap_or_else(|| central.to_owned());
        let template = connections.configuration(&template_name)?;
        let driver = DatabaseDriver::try_from(connections.connection(&template_name)?.driver())?;
        let manager = Arc::clone(managers.get(driver).ok_or_else(|| {
            TenancyError::UnsupportedDriver(format!(
                "no database manager is registered for {driver}"
            ))
        })?);

        let name = match tenant.get_str(keys::DB_NAME) {
            Some(name) => name.to_owned(),
            None => {
                let suffix = if config.db_suffix.is_empty() {
                    manager.default_suffix()
                } else {
                    config.db_suffix.as_str()
                };
                format!("{}{}{}", config.db_prefix, tenant.id, suffix)
            }
        };
        validate_database_name(&name, manager.names_are_files())?;

        let mut admin = template.clone();
        admin.read = None;
        admin.write = None;
        admin.sticky = false;
        admin.max_connections = 1;

        let mut tenant_config = template;
        tenant_config.read = None;
        tenant_config.write = None;
        tenant_config.sticky = false;
        tenant_config.max_connections = config.db_max_connections.max(1);

        let mut database = Self {
            tenant_id: tenant.id.clone(),
            connection: connection_name(&tenant.id),
            name,
            driver,
            config: tenant_config,
            admin,
            path: None,
            manager,
        };
        let manager = Arc::clone(&database.manager);
        manager.prepare(&mut database, tenant, config)?;
        Ok(database)
    }

    /// The manager that creates and drops this database.
    #[must_use]
    pub fn manager(&self) -> &dyn DatabaseManager {
        &*self.manager
    }

    /// Whether the tenant's database exists.
    ///
    /// # Errors
    ///
    /// Fails when the server can't be asked.
    pub async fn exists(&self) -> laravel::Result<bool> {
        self.manager.exists(self).await
    }

    /// Create the tenant's database.
    ///
    /// # Errors
    ///
    /// Fails with [`TenancyError::DatabaseAlreadyExists`] or a server error, such as when the
    /// template's user may not create databases.
    pub async fn create(&self) -> laravel::Result<()> {
        self.manager.create(self).await
    }

    /// Drop the tenant's database and unregister its connection. Dropping one that doesn't
    /// exist succeeds.
    ///
    /// # Errors
    ///
    /// Fails when the server refuses.
    pub async fn delete(&self) -> laravel::Result<()> {
        db::manager().remove_connection(&self.connection);
        self.manager.delete(self).await
    }

    /// A one-off connection with the template's credentials, for managers to create and drop
    /// databases with. Close it when done.
    ///
    /// # Errors
    ///
    /// Fails when the connection can't be configured.
    pub fn admin_connection(&self) -> laravel::Result<AnyConnection> {
        db::manager().connect(self.admin.clone())
    }

    /// Run one statement on a fresh [`admin_connection`](Self::admin_connection). Only put
    /// names into `sql` that went through [`validate_database_name`] and
    /// [`DatabaseDriver::quote`].
    ///
    /// # Errors
    ///
    /// Fails when the server refuses the statement.
    pub async fn admin_statement(&self, sql: String) -> laravel::Result<()> {
        let admin = self.admin_connection()?;
        let result = admin.query(AssertSqlSafe(sql)).statement().await;
        admin.close().await;
        result.map(|_| ())
    }
}

/// Check a database, schema or file name before it's put into SQL or a path.
///
/// # Errors
///
/// Returns [`TenancyError::InvalidDatabaseName`] for anything but ASCII letters, digits, `_`
/// and `-` (and `.` in file names), or for names longer than 63 bytes.
pub fn validate_database_name(name: &str, file: bool) -> Result<(), TenancyError> {
    let valid = !name.is_empty()
        && name.len() <= 63
        && !name.starts_with('.')
        && name.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-' || (file && byte == b'.')
        });
    if valid {
        Ok(())
    } else {
        Err(TenancyError::InvalidDatabaseName(name.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_checked() {
        assert!(validate_database_name("tenantacme", false).is_ok());
        assert!(validate_database_name("tenant-acme_1", false).is_ok());
        assert!(validate_database_name("tenantacme.sqlite", true).is_ok());
        assert!(validate_database_name("tenantacme.sqlite", false).is_err());
        assert!(validate_database_name("a\"; DROP DATABASE x; --", false).is_err());
        assert!(validate_database_name("../etc", true).is_err());
        assert!(validate_database_name(".hidden", true).is_err());
        assert!(validate_database_name(&"x".repeat(64), false).is_err());
    }

    #[test]
    fn the_registry_has_a_manager_per_driver() {
        let registry = DatabaseManagerRegistry::with_defaults(PostgresMode::Schema);
        assert_eq!(registry.drivers().count(), 4);
        assert_eq!(
            registry
                .get(DatabaseDriver::Sqlite)
                .map(|manager| manager.default_suffix()),
            Some(".sqlite")
        );
    }
}
