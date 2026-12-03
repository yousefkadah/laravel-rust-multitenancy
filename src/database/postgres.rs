//! PostgreSQL: a database or a schema per tenant.

use futures_util::future::BoxFuture;
use laravel::db::{self, sqlx::AssertSqlSafe};

use super::{DatabaseDriver, DatabaseManager, TenantDatabase, source};
use crate::config::TenancyConfig;
use crate::support::string_enum;
use crate::tenant::Tenant;

string_enum! {
    /// How PostgreSQL keeps tenants apart (`TENANCY_POSTGRES_MODE`).
    #[derive(Default)]
    pub enum PostgresMode("PostgreSQL mode") {
        /// A database per tenant on the same server. The default.
        #[default]
        Database = "database",
        /// A schema per tenant inside the central database, selected with `search_path`.
        Schema = "schema",
    }
}

/// Keeps each tenant in its own PostgreSQL database (`database` mode) or in its own schema of
/// the central database (`schema` mode, through `search_path`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PostgresDatabaseManager {
    mode: PostgresMode,
}

impl PostgresDatabaseManager {
    /// A manager for `mode`.
    #[must_use]
    pub const fn new(mode: PostgresMode) -> Self {
        Self { mode }
    }

    /// Whether tenants get a database or a schema.
    #[must_use]
    pub const fn mode(&self) -> PostgresMode {
        self.mode
    }
}

impl DatabaseManager for PostgresDatabaseManager {
    fn prepare(
        &self,
        database: &mut TenantDatabase,
        tenant: &Tenant,
        _config: &TenancyConfig,
    ) -> laravel::Result<()> {
        match self.mode {
            PostgresMode::Database => {
                database.config.source =
                    source::with_database(&database.config.source, &database.name, tenant)?;
            }
            PostgresMode::Schema => {
                let search_path = format!(
                    "SET search_path TO {}",
                    DatabaseDriver::Postgres.quote(&database.name)
                );
                database.config = database
                    .config
                    .clone()
                    .initialize(AssertSqlSafe(search_path));
                database.config.source = source::with_credentials(&database.config.source, tenant)?;
            }
        }
        Ok(())
    }

    fn exists<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            let admin = database.admin_connection()?;
            let name = &database.name;
            let found = match self.mode {
                PostgresMode::Database => {
                    db::query!(
                        admin,
                        "SELECT datname FROM pg_database WHERE datname = {name}"
                    )
                    .select_one()
                    .await
                }
                PostgresMode::Schema => db::query!(
                    admin,
                    "SELECT schema_name FROM information_schema.schemata WHERE schema_name = {name}"
                )
                .select_one()
                .await,
            };
            admin.close().await;
            Ok(found?.is_some())
        })
    }

    fn create<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<()>> {
        let name = DatabaseDriver::Postgres.quote(&database.name);
        let sql = match self.mode {
            PostgresMode::Database => format!("CREATE DATABASE {name}"),
            PostgresMode::Schema => format!("CREATE SCHEMA {name}"),
        };
        Box::pin(database.admin_statement(sql))
    }

    fn delete<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<()>> {
        let name = DatabaseDriver::Postgres.quote(&database.name);
        Box::pin(async move {
            match self.mode {
                PostgresMode::Database => {
                    // `WITH (FORCE)` ends the sessions still connected, from PostgreSQL 13...
                    let forced = database
                        .admin_statement(format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)"))
                        .await;
                    if forced.is_err() {
                        database
                            .admin_statement(format!("DROP DATABASE IF EXISTS {name}"))
                            .await?;
                    }
                    Ok(())
                }
                PostgresMode::Schema => {
                    database
                        .admin_statement(format!("DROP SCHEMA IF EXISTS {name} CASCADE"))
                        .await
                }
            }
        })
    }
}
