//! Tenant databases: naming them, connecting to them, and creating and dropping them.
//!
//! A tenant's connection copies a *template* connection (the central one unless
//! `TENANCY_DB_TEMPLATE_CONNECTION` or the tenant's `tenancy_db_connection` names another) and
//! changes only what makes it the tenant's:
//!
//! | Driver | Tenant database |
//! | --- | --- |
//! | SQLite | The file `<sqlite dir>/<prefix><id><suffix>`, `.sqlite` by default |
//! | PostgreSQL, `database` mode | The database `<prefix><id><suffix>` on the same server |
//! | PostgreSQL, `schema` mode | The schema `<prefix><id><suffix>` in the central database, through `search_path` |
//! | MySQL, MariaDB | The database `<prefix><id><suffix>` on the same server |
//!
//! Every name is checked against `[A-Za-z0-9_-]` (plus `.` for SQLite files) before it reaches
//! SQL, and identifiers are quoted, so a tenant ID can never inject SQL.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use laravel::config::database::{ConnectionConfig, Source};
use laravel::db::{self, AnyConnection, Driver, sqlx::AssertSqlSafe};

mod driver;
mod postgres;

pub use driver::DatabaseDriver;
pub use postgres::PostgresMode;

use crate::config::TenancyConfig;
use crate::error::TenancyError;
use crate::tenant::{Tenant, keys};

/// How a tenant's data is kept apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Isolation {
    /// A SQLite file per tenant.
    SqliteFile,
    /// A database per tenant on a PostgreSQL, MySQL or MariaDB server.
    Database,
    /// A PostgreSQL schema per tenant.
    PostgresSchema,
}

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
    pub driver: Driver,
    /// How the tenant's data is kept apart.
    pub isolation: Isolation,
    /// The tenant's connection.
    pub config: ConnectionConfig,
    /// The template's connection, which creates and drops tenant databases.
    pub admin: ConnectionConfig,
    /// The SQLite file, for [`Isolation::SqliteFile`].
    pub path: Option<PathBuf>,
}

impl std::fmt::Debug for TenantDatabase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TenantDatabase")
            .field("tenant_id", &self.tenant_id)
            .field("connection", &self.connection)
            .field("name", &self.name)
            .field("driver", &self.driver)
            .field("isolation", &self.isolation)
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
    /// Fails when the template connection isn't defined, uses a driver the package can't derive a
    /// tenant database from, or the derived name isn't a safe identifier.
    pub fn plan(tenant: &Tenant, config: &TenancyConfig, central: &str) -> laravel::Result<Self> {
        crate::tenant::validate_id(&tenant.id)?;
        let manager = db::manager();
        let template_name = tenant
            .get_str(keys::DB_CONNECTION)
            .map(str::to_owned)
            .or_else(|| {
                (!config.db_template_connection.is_empty())
                    .then(|| config.db_template_connection.clone())
            })
            .unwrap_or_else(|| central.to_owned());
        let template = manager.configuration(&template_name)?;
        let driver = manager.connection(&template_name)?.driver();

        let isolation = match driver {
            Driver::Sqlite => Isolation::SqliteFile,
            Driver::Postgres if config.postgres_mode()? == PostgresMode::Schema => {
                Isolation::PostgresSchema
            }
            _ => Isolation::Database,
        };

        let name = match tenant.get_str(keys::DB_NAME) {
            Some(name) => name.to_owned(),
            None => {
                let suffix = if isolation == Isolation::SqliteFile && config.db_suffix.is_empty() {
                    ".sqlite"
                } else {
                    config.db_suffix.as_str()
                };
                format!("{}{}{}", config.db_prefix, tenant.id, suffix)
            }
        };
        validate_database_name(&name, isolation == Isolation::SqliteFile)?;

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

        let mut path = None;
        tenant_config.source = match isolation {
            Isolation::SqliteFile => {
                let file = sqlite_directory(&tenant_config.source, config)?.join(&name);
                let url = format!("sqlite://{}?mode=rwc", file.display());
                path = Some(file);
                Source::Url(url)
            }
            Isolation::Database => with_database(&tenant_config.source, &name, tenant)?,
            Isolation::PostgresSchema => {
                tenant_config = tenant_config.initialize(AssertSqlSafe(format!(
                    "SET search_path TO {}",
                    quote(driver, &name)
                )));
                with_credentials(&tenant_config.source, tenant)?
            }
        };

        Ok(Self {
            tenant_id: tenant.id.clone(),
            connection: connection_name(&tenant.id),
            name,
            driver,
            isolation,
            config: tenant_config,
            admin,
            path,
        })
    }

    /// Whether the tenant's database exists.
    ///
    /// # Errors
    ///
    /// Fails when the server can't be asked.
    pub async fn exists(&self) -> laravel::Result<bool> {
        match self.isolation {
            Isolation::SqliteFile => Ok(self
                .path
                .as_ref()
                .is_some_and(|path| absolute(path).exists())),
            Isolation::Database => {
                let admin = self.admin_connection()?;
                let name = &self.name;
                let found = match self.driver {
                    Driver::Postgres => {
                        db::query!(admin, "SELECT datname FROM pg_database WHERE datname = {name}")
                            .select_one()
                            .await?
                    }
                    _ => {
                        db::query!(
                            admin,
                            "SELECT SCHEMA_NAME FROM information_schema.SCHEMATA WHERE SCHEMA_NAME = {name}"
                        )
                        .select_one()
                        .await?
                    }
                };
                admin.close().await;
                Ok(found.is_some())
            }
            Isolation::PostgresSchema => {
                let admin = self.admin_connection()?;
                let name = &self.name;
                let found = db::query!(
                    admin,
                    "SELECT schema_name FROM information_schema.schemata WHERE schema_name = {name}"
                )
                .select_one()
                .await?;
                admin.close().await;
                Ok(found.is_some())
            }
        }
    }

    /// Create the tenant's database.
    ///
    /// # Errors
    ///
    /// Fails when the database exists already, or the template's user may not create databases.
    pub async fn create(&self) -> laravel::Result<()> {
        match self.isolation {
            Isolation::SqliteFile => {
                let path = absolute(self.path.as_ref().expect("a SQLite tenant has a path"));
                if let Some(parent) = path.parent() {
                    tokio::fs::create_dir_all(parent).await?;
                }
                tokio::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)
                    .await
                    .map_err(|error| {
                        laravel::Error::msg(format!(
                            "the tenant database `{}` couldn't be created: {error}",
                            path.display()
                        ))
                    })?;
                Ok(())
            }
            Isolation::Database => {
                let sql = match self.driver {
                    Driver::Postgres => {
                        format!("CREATE DATABASE {}", quote(self.driver, &self.name))
                    }
                    _ => format!(
                        "CREATE DATABASE {} CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci",
                        quote(self.driver, &self.name)
                    ),
                };
                self.admin_statement(sql).await
            }
            Isolation::PostgresSchema => {
                self.admin_statement(format!("CREATE SCHEMA {}", quote(self.driver, &self.name)))
                    .await
            }
        }
    }

    /// Drop the tenant's database. Dropping one that doesn't exist succeeds.
    ///
    /// # Errors
    ///
    /// Fails when the server refuses.
    pub async fn delete(&self) -> laravel::Result<()> {
        db::manager().remove_connection(&self.connection);
        match self.isolation {
            Isolation::SqliteFile => {
                let path = absolute(self.path.as_ref().expect("a SQLite tenant has a path"));
                for file in [
                    path.clone(),
                    with_extra_extension(&path, "-wal"),
                    with_extra_extension(&path, "-shm"),
                ] {
                    match tokio::fs::remove_file(&file).await {
                        Ok(()) => {}
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                        Err(error) => return Err(error.into()),
                    }
                }
                Ok(())
            }
            Isolation::Database => {
                let name = quote(self.driver, &self.name);
                match self.driver {
                    Driver::Postgres => {
                        // `WITH (FORCE)` ends the sessions still connected, from PostgreSQL 13...
                        if self
                            .admin_statement(format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)"))
                            .await
                            .is_err()
                        {
                            self.admin_statement(format!("DROP DATABASE IF EXISTS {name}"))
                                .await?;
                        }
                        Ok(())
                    }
                    _ => {
                        self.admin_statement(format!("DROP DATABASE IF EXISTS {name}"))
                            .await
                    }
                }
            }
            Isolation::PostgresSchema => {
                self.admin_statement(format!(
                    "DROP SCHEMA IF EXISTS {} CASCADE",
                    quote(self.driver, &self.name)
                ))
                .await
            }
        }
    }

    fn admin_connection(&self) -> laravel::Result<AnyConnection> {
        db::manager().connect(self.admin.clone())
    }

    async fn admin_statement(&self, sql: String) -> laravel::Result<()> {
        let admin = self.admin_connection()?;
        let result = admin.query(AssertSqlSafe(sql)).statement().await;
        admin.close().await;
        result.map(|_| ())
    }
}

/// Keeps a bounded set of tenant connections registered with Laravel's `DatabaseManager`.
///
/// Registering a connection doesn't open it. When more than `limit` tenants have connections,
/// the least recently used idle one is unregistered, which closes its pool once its last query
/// finishes. Connections a request is using are never evicted.
#[derive(Debug, Default)]
pub struct TenantConnections {
    state: Mutex<ConnectionsState>,
}

#[derive(Debug, Default)]
struct ConnectionsState {
    tick: u64,
    entries: HashMap<String, ConnectionEntry>,
}

#[derive(Debug)]
struct ConnectionEntry {
    fingerprint: String,
    last_used: u64,
    active: usize,
}

/// Marks a tenant connection as in use until dropped.
#[derive(Debug)]
pub struct ConnectionLease<'a> {
    connections: &'a TenantConnections,
    name: String,
}

impl Drop for ConnectionLease<'_> {
    fn drop(&mut self) {
        let mut state = self
            .connections
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(entry) = state.entries.get_mut(&self.name) {
            entry.active = entry.active.saturating_sub(1);
        }
    }
}

impl TenantConnections {
    /// Register the tenant's connection if needed, and lease it until the lease drops.
    pub fn lease(&self, database: &TenantDatabase, limit: usize) -> ConnectionLease<'_> {
        let fingerprint = fingerprint(&database.config);
        let manager = db::manager();
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.tick += 1;
        let tick = state.tick;

        let registered = manager.connection_names().contains(&database.connection);
        match state.entries.get_mut(&database.connection) {
            Some(entry) if registered && entry.fingerprint == fingerprint => {
                entry.last_used = tick;
                entry.active += 1;
            }
            _ => {
                manager.add_connection(database.connection.clone(), database.config.clone());
                state.entries.insert(
                    database.connection.clone(),
                    ConnectionEntry {
                        fingerprint,
                        last_used: tick,
                        active: 1,
                    },
                );
            }
        }

        while state.entries.len() > limit.max(1) {
            let idle = state
                .entries
                .iter()
                .filter(|(name, entry)| entry.active == 0 && **name != database.connection)
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(name, _)| name.clone());
            let Some(name) = idle else { break };
            state.entries.remove(&name);
            manager.remove_connection(&name);
        }

        ConnectionLease {
            connections: self,
            name: database.connection.clone(),
        }
    }

    /// Forget and unregister a tenant's connection, such as after its database was dropped.
    pub fn forget(&self, connection: &str) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.entries.remove(connection);
        db::manager().remove_connection(connection);
    }

    /// How many tenant connections are registered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entries
            .len()
    }

    /// Whether no tenant connection is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// What tells two tenant connection configurations apart, without keeping secrets around.
fn fingerprint(config: &ConnectionConfig) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    if let Source::Url(url) = &config.source {
        url.hash(&mut hasher);
    }
    for sql in &config.init_sql {
        sql.as_str().hash(&mut hasher);
    }
    config.max_connections.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

/// Check a database, schema or file name before it's put into SQL or a path.
///
/// # Errors
///
/// Returns [`TenancyError::InvalidDatabaseName`] for anything but ASCII letters, digits, `_` and
/// `-` (and `.` in file names), or for names longer than 63 bytes.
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

/// Quote a checked identifier for the driver.
fn quote(driver: Driver, name: &str) -> String {
    match driver {
        Driver::MySql | Driver::MariaDb => format!("`{name}`"),
        _ => format!("\"{name}\""),
    }
}

/// The template's URL with the tenant's database name and any per-tenant credentials.
fn with_database(source: &Source, name: &str, tenant: &Tenant) -> laravel::Result<Source> {
    match source {
        Source::Url(url) => {
            let mut parsed = parse_url(url)?;
            parsed.set_path(&format!("/{name}"));
            apply_credentials(&mut parsed, tenant)?;
            Ok(Source::Url(parsed.to_string()))
        }
        #[cfg(feature = "postgres")]
        Source::Postgres(options) => Ok(Source::Postgres(typed::postgres(
            options.clone().database(name),
            tenant,
        ))),
        #[cfg(feature = "mysql")]
        Source::MySql(options) => Ok(Source::MySql(typed::mysql(
            options.clone().database(name),
            tenant,
        ))),
        #[cfg(feature = "mysql")]
        Source::MariaDb(options) => Ok(Source::MariaDb(typed::mysql(
            options.clone().database(name),
            tenant,
        ))),
        _ => Err(TenancyError::UnsupportedDriver(
            "the template connection must be configured with a URL, or the package's \
             `postgres`/`mysql` feature enabled for typed options"
                .into(),
        )
        .into()),
    }
}

/// The template's URL with any per-tenant credentials, keeping its database.
fn with_credentials(source: &Source, tenant: &Tenant) -> laravel::Result<Source> {
    match source {
        Source::Url(url) => {
            let mut parsed = parse_url(url)?;
            apply_credentials(&mut parsed, tenant)?;
            Ok(Source::Url(parsed.to_string()))
        }
        other => Ok(other.clone()),
    }
}

fn parse_url(url: &str) -> laravel::Result<url::Url> {
    url::Url::parse(url).map_err(|error| {
        laravel::Error::msg(format!("the template connection's URL is invalid: {error}"))
    })
}

fn apply_credentials(url: &mut url::Url, tenant: &Tenant) -> laravel::Result<()> {
    let invalid = || laravel::Error::msg("the tenant's database credentials don't fit in a URL");
    if let Some(username) = tenant.get_str(keys::DB_USERNAME) {
        url.set_username(username).map_err(|()| invalid())?;
    }
    if let Some(password) = tenant.get_str(keys::DB_PASSWORD) {
        url.set_password(Some(password)).map_err(|()| invalid())?;
    }
    if let Some(host) = tenant.get_str(keys::DB_HOST) {
        let (host, port) = match host.rsplit_once(':') {
            Some((host, port)) if port.parse::<u16>().is_ok() => (host, port.parse().ok()),
            _ => (host, None),
        };
        url.set_host(Some(host)).map_err(|_| invalid())?;
        if port.is_some() {
            url.set_port(port).map_err(|()| invalid())?;
        }
    }
    Ok(())
}

#[cfg(any(feature = "postgres", feature = "mysql"))]
mod typed {
    use crate::tenant::{Tenant, keys};

    #[cfg(feature = "postgres")]
    pub fn postgres(
        mut options: laravel::db::sqlx::postgres::PgConnectOptions,
        tenant: &Tenant,
    ) -> laravel::db::sqlx::postgres::PgConnectOptions {
        if let Some(username) = tenant.get_str(keys::DB_USERNAME) {
            options = options.username(username);
        }
        if let Some(password) = tenant.get_str(keys::DB_PASSWORD) {
            options = options.password(password);
        }
        if let Some(host) = tenant.get_str(keys::DB_HOST) {
            options = options.host(host);
        }
        options
    }

    #[cfg(feature = "mysql")]
    pub fn mysql(
        mut options: laravel::db::sqlx::mysql::MySqlConnectOptions,
        tenant: &Tenant,
    ) -> laravel::db::sqlx::mysql::MySqlConnectOptions {
        if let Some(username) = tenant.get_str(keys::DB_USERNAME) {
            options = options.username(username);
        }
        if let Some(password) = tenant.get_str(keys::DB_PASSWORD) {
            options = options.password(password);
        }
        if let Some(host) = tenant.get_str(keys::DB_HOST) {
            options = options.host(host);
        }
        options
    }
}

/// Where SQLite tenant databases live: `TENANCY_SQLITE_DIRECTORY`, else the central database's
/// directory, else `database/`.
fn sqlite_directory(source: &Source, config: &TenancyConfig) -> laravel::Result<PathBuf> {
    if !config.sqlite_directory.is_empty() {
        return Ok(PathBuf::from(&config.sqlite_directory));
    }
    let Source::Url(url) = source else {
        return Ok(PathBuf::from("database"));
    };
    let path = url
        .strip_prefix("sqlite://")
        .or_else(|| url.strip_prefix("sqlite:"))
        .unwrap_or(url);
    let path = path.split('?').next().unwrap_or_default();
    if path.is_empty() || path.contains(":memory:") {
        return Ok(PathBuf::from("database"));
    }
    Ok(Path::new(path)
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf))
}

/// `path` resolved against the application's base path, as Laravel resolves SQLite URLs.
fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    if laravel::context::Context::current().is_some() {
        return laravel::config().app.base_path.join(path);
    }
    path.to_path_buf()
}

fn with_extra_extension(path: &Path, extra: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(extra);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_checked() {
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
    fn urls_get_the_tenant_database_and_credentials() {
        let mut tenant = Tenant::new("acme");
        let source =
            Source::Url("postgres://app:secret@db.internal:5432/central?sslmode=prefer".into());
        let Source::Url(url) = with_database(&source, "tenantacme", &tenant).unwrap() else {
            panic!("expected a URL");
        };
        assert_eq!(
            url,
            "postgres://app:secret@db.internal:5432/tenantacme?sslmode=prefer"
        );

        tenant
            .set(keys::DB_USERNAME, "acme_user")
            .set(keys::DB_PASSWORD, "p@ss")
            .set(keys::DB_HOST, "acme-db.internal:6432");
        let Source::Url(url) = with_database(&source, "tenantacme", &tenant).unwrap() else {
            panic!("expected a URL");
        };
        assert_eq!(
            url,
            "postgres://acme_user:p%40ss@acme-db.internal:6432/tenantacme?sslmode=prefer"
        );
    }

    #[test]
    fn sqlite_tenants_live_next_to_the_central_database() {
        let config = TenancyConfig::default();
        let dir = sqlite_directory(
            &Source::Url("sqlite://storage/app/database.sqlite?mode=rwc".into()),
            &config,
        );
        assert_eq!(dir.unwrap(), PathBuf::from("storage/app"));
        let dir = sqlite_directory(&Source::Url("sqlite::memory:".into()), &config);
        assert_eq!(dir.unwrap(), PathBuf::from("database"));
    }
}
