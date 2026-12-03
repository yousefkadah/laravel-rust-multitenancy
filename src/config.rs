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

/// How a request finds its tenant.
///
/// The domain-based modes and request data run as a *global* middleware, before the session
/// starts, so sessions, authentication and everything after them already run inside the tenant.
/// Path identification needs the matched route, so it runs as route middleware inside
/// [`routes::tenant`](crate::routes::tenant).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Identification {
    /// A full hostname registered in the `domains` table, such as `acme.com`.
    Domain,
    /// The first label of a subdomain of a central domain, such as `acme` in `acme.example.com`.
    Subdomain,
    /// A registered domain, or else a subdomain of a central domain. The default.
    DomainOrSubdomain,
    /// The `{tenant}` route parameter of a [`routes::tenant`](crate::routes::tenant) group.
    Path,
    /// The `X-Tenant` header (or `TENANCY_HEADER`), then the `?tenant=` query parameter.
    RequestData,
    /// The host of the request's `Origin` header, matched like `Domain`. For SPAs calling an API.
    Origin,
    /// No automatic identification. Attach the `InitializeTenancyBy*` middleware yourself.
    Manual,
}

impl Identification {
    /// Parse a `TENANCY_IDENTIFICATION` value.
    ///
    /// # Errors
    ///
    /// Returns the list of valid values when `value` isn't one of them.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "domain" => Ok(Self::Domain),
            "subdomain" => Ok(Self::Subdomain),
            "" | "domain_or_subdomain" => Ok(Self::DomainOrSubdomain),
            "path" => Ok(Self::Path),
            "request_data" | "header" => Ok(Self::RequestData),
            "origin" => Ok(Self::Origin),
            "manual" | "none" => Ok(Self::Manual),
            other => Err(format!(
                "TENANCY_IDENTIFICATION `{other}` isn't one of domain, subdomain, domain_or_subdomain, path, \
                 request_data, origin, manual"
            )),
        }
    }

    /// Whether this mode runs as global middleware rather than route middleware.
    #[must_use]
    pub const fn is_global(self) -> bool {
        matches!(
            self,
            Self::Domain
                | Self::Subdomain
                | Self::DomainOrSubdomain
                | Self::RequestData
                | Self::Origin
        )
    }
}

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
    /// `queue`, `log`.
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
    /// the central database).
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
    /// How requests identify their tenant: `domain_or_subdomain` (default), `domain`, `subdomain`,
    /// `path`, `request_data`, `origin` or `manual`.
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
    /// The parsed identification mode.
    ///
    /// # Errors
    ///
    /// Fails when `TENANCY_IDENTIFICATION` isn't a known mode.
    pub fn identification(&self) -> Result<Identification, String> {
        Identification::parse(&self.identification)
    }

    /// Whether the named bootstrapper is enabled.
    #[must_use]
    pub fn bootstraps(&self, name: &str) -> bool {
        self.bootstrappers
            .iter()
            .any(|enabled| enabled.trim().eq_ignore_ascii_case(name))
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

/// `host` without a `:port`, keeping bracketed IPv6 addresses whole.
pub(crate) fn strip_port(host: &str) -> &str {
    if host.starts_with('[') {
        return host
            .split_once(']')
            .map_or(host, |(ip, _)| &host[..=ip.len()]);
    }
    host.split(':').next().unwrap_or(host)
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
    fn identification_modes_parse() {
        assert_eq!(Identification::parse("path"), Ok(Identification::Path));
        assert_eq!(
            Identification::parse("Domain-Or-Subdomain"),
            Ok(Identification::DomainOrSubdomain)
        );
        assert!(Identification::parse("nope").is_err());
    }
}
