//! The `TENANCY_*` settings.
//!
//! Every setting has the same name and default as in the sibling package for Laravel Go, so a Rust
//! service and a Go service can share one central tenant registry. Each field reads one environment
//! variable. Applications change a field in code with `section_mut`:
//!
//! ```no_run
//! use laravel::Application;
//! use tenancy::TenancyConfig;
//!
//! Application::configure().with_config(|config, _| {
//!     config.section_mut::<TenancyConfig>().db_prefix = "customer_".into();
//! });
//! ```

use laravel::config::Section;

use crate::bootstrappers::BootstrapperKind;
use crate::database::PostgresMode;
use crate::error::TenancyError;
use crate::identification::IdentificationStrategy;
use crate::lifecycle::{ExecutionMode, LifecycleStep};
use crate::support::strip_port;

/// The package's settings, read from `TENANCY_*` environment variables.
///
/// The first block matches the cross-language contract shared with `laravel-go-multitenancy`
/// exactly. The settings after it are Rust-specific extensions.
#[derive(Debug, Clone, Section)]
pub struct TenancyConfig {
    /// Hosts that belong to the central application. Requests on them never identify a tenant.
    #[env("TENANCY_CENTRAL_DOMAINS", separator = ",", default = vec!["localhost".to_owned(), "127.0.0.1".to_owned()])]
    pub central_domains: Vec<String>,

    /// Bootstrappers that run when a tenant is initialized: `database`, `cache`, `filesystem`,
    /// `queue`, `session`, `redis`, `log`, `url`. See [`BootstrapperKind`].
    #[env("TENANCY_BOOTSTRAPPERS", separator = ",", default = vec!["database".to_owned(), "cache".to_owned(), "filesystem".to_owned(), "queue".to_owned()])]
    pub bootstrappers: Vec<String>,

    /// Tenant database names are `prefix + id + suffix`.
    #[env("TENANCY_DB_PREFIX", default = "tenant")]
    pub db_prefix: String,

    /// Appended to the tenant database name. SQLite tenants get `.sqlite` when this is empty.
    #[env("TENANCY_DB_SUFFIX", default = "")]
    pub db_suffix: String,

    /// The connection whose driver, host and credentials tenant databases copy. Empty means the
    /// central connection.
    #[env("TENANCY_DB_TEMPLATE_CONNECTION", default = "")]
    pub db_template_connection: String,

    /// `database` (one PostgreSQL database per tenant) or `schema` (one schema per tenant inside
    /// the central database). See [`PostgresMode`].
    #[env("TENANCY_POSTGRES_MODE", default = "database")]
    pub postgres_mode: String,

    /// Cache key prefix while a tenant is active. `%tenant%` is replaced with the tenant's ID.
    #[env("TENANCY_CACHE_PREFIX", default = "tenant_%tenant%_")]
    pub cache_prefix: String,

    /// Per-tenant directory for tenant-scoped disks. `%tenant%` is replaced with the tenant's ID.
    #[env("TENANCY_FILESYSTEM_SUFFIX", default = "tenant%tenant%")]
    pub filesystem_suffix: String,

    /// The header that request-data identification reads.
    #[env("TENANCY_HEADER", default = "X-Tenant")]
    pub header: String,

    /// The query parameter that request-data identification reads.
    #[env("TENANCY_QUERY_PARAMETER", default = "tenant")]
    pub query_parameter: String,

    /// The route parameter that path identification reads.
    #[env("TENANCY_PATH_PARAMETER", default = "tenant")]
    pub path_parameter: String,

    /// Seconds to remember a domain's tenant in memory. `0` turns the resolver cache off.
    #[env("TENANCY_RESOLVER_CACHE_TTL", default = 0)]
    pub resolver_cache_ttl: u64,

    /// Create the tenant's database when the tenant is created.
    #[env("TENANCY_CREATE_DATABASE", default = true)]
    pub create_database: bool,

    /// Run the tenant migrations after creating the database.
    #[env("TENANCY_MIGRATE_DATABASE", default = true)]
    pub migrate_database: bool,

    /// Run the tenant seeder after migrating.
    #[env("TENANCY_SEED_DATABASE", default = false)]
    pub seed_database: bool,

    /// Drop the tenant's database when the tenant is deleted.
    #[env("TENANCY_DELETE_DATABASE", default = true)]
    pub delete_database: bool,

    /// Run the create → migrate → seed pipeline as a queued job instead of inline.
    #[env("TENANCY_QUEUE_LIFECYCLE", default = false)]
    pub queue_lifecycle: bool,

    // ---- Rust-specific extensions (not part of the shared contract) ----
    /// How requests identify their tenant: an [`IdentificationStrategy`] (`domain_or_subdomain`
    /// by default), or `manual` to attach the `InitializeTenancyBy*` middleware yourself.
    #[env("TENANCY_IDENTIFICATION", default = "domain_or_subdomain")]
    pub identification: String,

    /// The central connection, where the `tenants` and `domains` tables live. Empty means the
    /// application's default connection at startup.
    #[env("TENANCY_CENTRAL_CONNECTION", default = "")]
    pub central_connection: String,

    /// Pool size of each tenant connection.
    #[env("TENANCY_DB_MAX_CONNECTIONS", default = 5)]
    pub db_max_connections: u32,

    /// How many tenant connections stay registered at once. The least recently used one closes
    /// when a new tenant needs a slot.
    #[env("TENANCY_DB_MAX_TENANT_CONNECTIONS", default = 100)]
    pub db_max_tenant_connections: usize,

    /// Directory for SQLite tenant databases, relative to the application's base path. Empty
    /// means the directory of the central SQLite database.
    #[env("TENANCY_SQLITE_DIRECTORY", default = "")]
    pub sqlite_directory: String,

    /// Disks that `tenancy::storage` scopes per tenant. Others are shared.
    #[env("TENANCY_FILESYSTEM_DISKS", separator = ",", default = vec!["local".to_owned(), "public".to_owned()])]
    pub filesystem_disks: Vec<String>,

    /// Wrap the default cache store so its keys are prefixed per tenant.
    #[env("TENANCY_CACHE_WRAP_DEFAULT", default = true)]
    pub cache_wrap_default: bool,

    /// Seconds an impersonation token stays valid.
    #[env("TENANCY_IMPERSONATION_TTL", default = 60)]
    pub impersonation_ttl: u64,

    /// Set by `tenants:run` in the child processes it starts: the tenant the whole process runs
    /// as. Leave it empty.
    #[env("TENANCY_RUN_TENANT", default = "")]
    pub run_tenant: String,
}

impl TenancyConfig {
    /// Check every setting that must be one of a set of values. The provider calls this at
    /// startup, so a typo stops the application with a clear error.
    ///
    /// # Errors
    ///
    /// Returns the first invalid setting.
    pub fn validate(&self) -> Result<(), TenancyError> {
        self.identification()?;
        self.bootstrapper_kinds()?;
        self.postgres_mode()?;
        Ok(())
    }

    /// The identification strategy, or `None` for `manual`.
    ///
    /// # Errors
    ///
    /// Fails when `TENANCY_IDENTIFICATION` isn't a strategy or `manual`.
    pub fn identification(&self) -> Result<Option<IdentificationStrategy>, TenancyError> {
        match self.identification.trim().to_ascii_lowercase().as_str() {
            "" => Ok(Some(IdentificationStrategy::default())),
            "manual" | "none" => Ok(None),
            value => value
                .parse()
                .map(Some)
                .map_err(|error: TenancyError| error.for_setting("TENANCY_IDENTIFICATION")),
        }
    }

    /// The enabled bootstrappers, in the order they run, without duplicates.
    ///
    /// # Errors
    ///
    /// Fails when `TENANCY_BOOTSTRAPPERS` names an unknown bootstrapper.
    pub fn bootstrapper_kinds(&self) -> Result<Vec<BootstrapperKind>, TenancyError> {
        let mut kinds = Vec::new();
        for name in self
            .bootstrappers
            .iter()
            .filter(|name| !name.trim().is_empty())
        {
            let kind: BootstrapperKind = name
                .parse()
                .map_err(|error: TenancyError| error.for_setting("TENANCY_BOOTSTRAPPERS"))?;
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        kinds.sort_unstable();
        Ok(kinds)
    }

    /// Whether the bootstrapper is enabled.
    #[must_use]
    pub fn bootstraps(&self, kind: BootstrapperKind) -> bool {
        self.bootstrappers.iter().any(|name| {
            name.parse::<BootstrapperKind>()
                .is_ok_and(|parsed| parsed == kind)
        })
    }

    /// How PostgreSQL keeps tenants apart.
    ///
    /// # Errors
    ///
    /// Fails when `TENANCY_POSTGRES_MODE` isn't `database` or `schema`.
    pub fn postgres_mode(&self) -> Result<PostgresMode, TenancyError> {
        if self.postgres_mode.trim().is_empty() {
            return Ok(PostgresMode::default());
        }
        self.postgres_mode
            .parse()
            .map_err(|error: TenancyError| error.for_setting("TENANCY_POSTGRES_MODE"))
    }

    /// Where the create pipeline runs.
    #[must_use]
    pub fn lifecycle_mode(&self) -> ExecutionMode {
        ExecutionMode::from(self.queue_lifecycle)
    }

    /// Whether a lifecycle step is switched on.
    #[must_use]
    pub fn runs(&self, step: LifecycleStep) -> bool {
        match step {
            LifecycleStep::CreateDatabase => self.create_database,
            LifecycleStep::MigrateDatabase => self.migrate_database,
            LifecycleStep::SeedDatabase => self.seed_database,
            LifecycleStep::DeleteDatabase => self.delete_database,
            LifecycleStep::DeleteDomains => true,
        }
    }

    /// The central connection's name: `TENANCY_CENTRAL_CONNECTION`, else the application's
    /// default connection.
    #[must_use]
    pub fn central_connection_name(&self, config: &laravel::config::Config) -> String {
        if self.central_connection.trim().is_empty() {
            config.database.default.clone()
        } else {
            self.central_connection.trim().to_owned()
        }
    }

    /// Whether `host` is one of the central domains. Comparison ignores case and a port.
    #[must_use]
    pub fn is_central_domain(&self, host: &str) -> bool {
        let host = strip_port(host);
        self.central_domains
            .iter()
            .any(|central| central.trim().eq_ignore_ascii_case(host))
    }

    /// The tenant label when `host` is a subdomain of a central domain, such as `acme` for
    /// `acme.example.com`. Nested subdomains (`a.b.example.com`) don't count.
    #[must_use]
    pub fn subdomain_of_central(&self, host: &str) -> Option<String> {
        let host = strip_port(host).to_ascii_lowercase();
        self.central_domains.iter().find_map(|central| {
            let central = central.trim().to_ascii_lowercase();
            let label = host.strip_suffix(&central)?.strip_suffix('.')?;
            (!label.is_empty() && !label.contains('.')).then(|| label.to_owned())
        })
    }

    /// `cache_prefix` with the tenant's ID filled in.
    #[must_use]
    pub fn cache_prefix_for(&self, tenant_id: &str) -> String {
        self.cache_prefix.replace("%tenant%", tenant_id)
    }

    /// `filesystem_suffix` with the tenant's ID filled in.
    #[must_use]
    pub fn filesystem_suffix_for(&self, tenant_id: &str) -> String {
        self.filesystem_suffix.replace("%tenant%", tenant_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> TenancyConfig {
        TenancyConfig {
            central_domains: vec!["example.com".into(), "localhost".into()],
            ..TenancyConfig::default()
        }
    }

    #[test]
    fn central_domains_ignore_case_and_port() {
        let config = config();
        assert!(config.is_central_domain("Example.com:8000"));
        assert!(!config.is_central_domain("acme.example.com"));
    }

    #[test]
    fn subdomains_of_central_domains() {
        let config = config();
        assert_eq!(
            config.subdomain_of_central("acme.example.com"),
            Some("acme".into())
        );
        assert_eq!(
            config.subdomain_of_central("acme.localhost:8000"),
            Some("acme".into())
        );
        assert_eq!(config.subdomain_of_central("a.b.example.com"), None);
        assert_eq!(config.subdomain_of_central("example.com"), None);
        assert_eq!(config.subdomain_of_central("acme.org"), None);
    }

    #[test]
    fn defaults_match_the_shared_contract() {
        let config = TenancyConfig::default();
        assert_eq!(config.central_domains, ["localhost", "127.0.0.1"]);
        assert_eq!(
            config.bootstrappers,
            ["database", "cache", "filesystem", "queue"]
        );
        assert_eq!(config.db_prefix, "tenant");
        assert_eq!(config.cache_prefix_for("acme"), "tenant_acme_");
        assert_eq!(config.filesystem_suffix_for("acme"), "tenantacme");
        assert_eq!(config.header, "X-Tenant");
        assert!(config.create_database && config.migrate_database && config.delete_database);
        assert!(!config.seed_database && !config.queue_lifecycle);
    }

    #[test]
    fn settings_parse_through_their_enums() {
        let mut config = TenancyConfig::default();
        assert_eq!(
            config.identification(),
            Ok(Some(IdentificationStrategy::DomainOrSubdomain))
        );
        config.identification = "manual".into();
        assert_eq!(config.identification(), Ok(None));
        config.identification = "nope".into();
        let error = config.validate().unwrap_err().to_string();
        assert!(
            error.starts_with("TENANCY_IDENTIFICATION `nope`"),
            "{error}"
        );

        config.identification = "path".into();
        config.bootstrappers = vec!["queue".into(), "Database".into(), "queue".into()];
        assert_eq!(
            config.bootstrapper_kinds(),
            Ok(vec![BootstrapperKind::Database, BootstrapperKind::Queue])
        );
        assert!(config.bootstraps(BootstrapperKind::Queue));
        assert!(!config.bootstraps(BootstrapperKind::Cache));
        config.bootstrappers.push("search".into());
        assert!(config.validate().is_err());

        assert_eq!(config.postgres_mode(), Ok(PostgresMode::Database));
        assert_eq!(config.lifecycle_mode(), ExecutionMode::Sync);
        assert!(config.runs(LifecycleStep::CreateDatabase));
        assert!(!config.runs(LifecycleStep::SeedDatabase));
    }
}
