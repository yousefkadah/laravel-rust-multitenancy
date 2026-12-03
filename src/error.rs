//! The package's errors. Each carries the HTTP status a request that hits it should get, so
//! returning one from a handler or middleware answers with that status.

use laravel::errors::Status;

use crate::identification::IdentificationStrategy;

/// What can go wrong while finding, creating or running a tenant.
///
/// Match on it after downcasting a `laravel::Error`:
///
/// ```no_run
/// # fn example(error: laravel::Error) {
/// if let Some(tenancy::TenancyError::TenantNotFound(id)) = error.downcast_ref() {
///     tracing::warn!(id, "No such tenant");
/// }
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Status)]
#[non_exhaustive]
pub enum TenancyError {
    /// No tenant has the ID.
    #[error("tenant `{0}` doesn't exist")]
    #[status(404)]
    TenantNotFound(String),

    /// The request's host, path, header or origin matched no tenant.
    #[error("no tenant could be identified by {by} `{value}`")]
    #[status(404)]
    TenantCouldNotBeIdentified {
        /// The strategy that looked for the tenant.
        by: IdentificationStrategy,
        /// The value that matched no tenant, such as the host.
        value: String,
    },

    /// A tenant route was requested on a central domain, or without a tenant.
    #[error("this route belongs to a tenant, but the request is for the central application")]
    #[status(404)]
    CentralDomainAccess,

    /// A central route was requested on a tenant's domain.
    #[error("this route belongs to the central application, but the request is for tenant `{0}`")]
    #[status(404)]
    TenantDomainAccess(String),

    /// Something needs an active tenant, but the code runs in the central application.
    #[error("tenancy isn't initialized: no tenant is active")]
    #[status(404)]
    NotInitialized,

    /// The tenant is in maintenance mode.
    #[error("tenant `{0}` is down for maintenance")]
    #[status(503)]
    UnderMaintenance(String),

    /// A tenant ID that isn't safe to use in database, file and cache names.
    #[error("`{0}` isn't a valid tenant ID: use 1-48 ASCII letters, digits, `_` or `-`")]
    #[status(422)]
    InvalidTenantId(String),

    /// A tenant with the ID already exists.
    #[error("tenant `{0}` already exists")]
    #[status(409)]
    TenantAlreadyExists(String),

    /// A domain or subdomain label that isn't a valid hostname.
    #[error("`{0}` isn't a valid domain")]
    #[status(422)]
    InvalidDomain(String),

    /// The domain already belongs to a tenant.
    #[error("the domain `{0}` already belongs to a tenant")]
    #[status(409)]
    DomainTaken(String),

    /// A database, schema or file name that can't be used safely in SQL or a path.
    #[error("`{0}` isn't a safe database name: use ASCII letters, digits, `_` or `-`")]
    InvalidDatabaseName(String),

    /// The tenant's database exists already.
    #[error("the tenant database `{0}` already exists")]
    #[status(409)]
    DatabaseAlreadyExists(String),

    /// No [`DatabaseManager`](crate::database::DatabaseManager) can host tenant databases on
    /// the template connection.
    #[error("tenant databases aren't supported here: {0}")]
    UnsupportedDriver(String),

    /// A setting or value that isn't one of the values it can take.
    #[error("{what} `{value}` isn't one of: {expected}")]
    InvalidValue {
        /// What was parsed, such as `TENANCY_IDENTIFICATION`.
        what: &'static str,
        /// The value given.
        value: String,
        /// The values it can take, comma separated.
        expected: String,
    },

    /// The session belongs to another tenant.
    #[error("the session belongs to another tenant")]
    #[status(403)]
    SessionMismatch,

    /// The impersonation token is missing, expired or for another tenant.
    #[error("the impersonation token is invalid or expired")]
    #[status(403)]
    InvalidImpersonationToken,
}

impl TenancyError {
    /// Name the setting an [`InvalidValue`](Self::InvalidValue) came from.
    #[must_use]
    pub(crate) fn for_setting(self, setting: &'static str) -> Self {
        match self {
            Self::InvalidValue {
                value, expected, ..
            } => Self::InvalidValue {
                what: setting,
                value,
                expected,
            },
            other => other,
        }
    }
}
