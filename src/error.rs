//! The package's errors. Each carries the HTTP status a request that hits it should get.

use laravel::errors::Status;

/// What can go wrong while finding, creating or running a tenant.
#[derive(Debug, thiserror::Error, Status)]
#[non_exhaustive]
pub enum TenancyError {
    /// No tenant has the ID.
    #[error("tenant `{0}` doesn't exist")]
    #[status(404)]
    TenantNotFound(String),

    /// The request's host, path, header or origin matched no tenant.
    #[error("no tenant could be identified by {by} `{value}`")]
    #[status(404)]
    CouldNotIdentify {
        /// How the request was identified, such as `domain`.
        by: &'static str,
        /// The value that matched no tenant, such as the host.
        value: String,
    },

    /// A tenant route was requested without a tenant, such as on a central domain.
    #[error("this route belongs to a tenant, but the request has none")]
    #[status(404)]
    TenantRequired,

    /// A central route was requested on a tenant's domain.
    #[error("this route belongs to the central application, but the request is for tenant `{0}`")]
    #[status(404)]
    CentralOnly(String),

    /// The tenant is in maintenance mode.
    #[error("tenant `{0}` is down for maintenance")]
    #[status(503)]
    UnderMaintenance(String),

    /// A tenant ID that isn't safe to use in database, file and cache names.
    #[error("`{0}` isn't a valid tenant ID: use 1-48 ASCII letters, digits, `_` or `-`")]
    #[status(422)]
    InvalidId(String),

    /// A tenant with the ID already exists.
    #[error("tenant `{0}` already exists")]
    #[status(409)]
    TenantExists(String),

    /// A domain or subdomain label that isn't a valid hostname.
    #[error("`{0}` isn't a valid domain")]
    #[status(422)]
    InvalidDomain(String),

    /// The domain already belongs to a tenant.
    #[error("the domain `{0}` already belongs to a tenant")]
    #[status(409)]
    DomainTaken(String),

    /// A database name or identifier that can't be used safely in SQL.
    #[error("`{0}` isn't a safe database identifier")]
    InvalidIdentifier(String),

    /// The template connection's driver can't host tenant databases this way.
    #[error("{0}")]
    Unsupported(String),

    /// The session belongs to another tenant.
    #[error("the session belongs to another tenant")]
    #[status(403)]
    SessionMismatch,

    /// The impersonation token is missing, expired or for another tenant.
    #[error("the impersonation token is invalid or expired")]
    #[status(403)]
    InvalidImpersonationToken,
}
