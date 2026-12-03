//! Finding a request's tenant, and the middleware that runs the request as it.
//!
//! With the default `TENANCY_IDENTIFICATION=domain_or_subdomain` the provider registers
//! [`IdentifyTenant`] as global middleware, so you never attach identification yourself: the
//! session, authentication and every handler already run inside the tenant. The
//! `InitializeTenancyBy*` middleware are for `TENANCY_IDENTIFICATION=manual`, when only some
//! routes should be tenant-aware.
//!
//! Each [`IdentificationStrategy`] has one [`Resolver`], one file each:
//!
//! | Strategy | Resolver | Reads | Central when |
//! | --- | --- | --- | --- |
//! | `domain` | [`DomainResolver`] | the host, matched against `domains` | the host is a central domain |
//! | `subdomain` | [`SubdomainResolver`] | the first label of `<label>.<central domain>` | the host is a central domain |
//! | `domain_or_subdomain` | [`DomainOrSubdomainResolver`] | a subdomain of a central domain, else the full host | the host is a central domain |
//! | `path` | [`PathResolver`] | the `{tenant}` route parameter | the route has none |
//! | `request_data` | [`RequestDataResolver`] | the `X-Tenant` header, then the `?tenant=` query parameter | neither is present |
//! | `origin` | [`OriginResolver`] | the host of the `Origin` header | there's no `Origin`, or it's central |
//!
//! A request that names a tenant that doesn't exist (or is still pending) gets a `404`
//! ([`TenancyError::TenantCouldNotBeIdentified`]), or whatever the
//! [`TenantNotFoundHandler`] answers. `TENANCY_RESOLVER_CACHE_TTL` wraps every resolver in a
//! [`CachedResolver`].

mod cached_resolver;
mod domain;
mod domain_or_subdomain;
mod guards;
mod middleware;
mod not_found;
mod origin;
mod path;
pub(crate) mod request;
mod request_data;
mod resolver;
pub mod routes;
mod strategy;
mod subdomain;

use laravel::http::Request;

pub use cached_resolver::CachedResolver;
pub use domain::DomainResolver;
pub use domain_or_subdomain::DomainOrSubdomainResolver;
pub use guards::{
    CentralDomainsOnly, PreventAccessFromCentralDomains, PreventAccessFromUnwantedDomains,
    RequireTenant,
};
pub use middleware::{
    IdentifyTenant, InitializeTenancyByDomain, InitializeTenancyByDomainOrSubdomain,
    InitializeTenancyByOriginHeader, InitializeTenancyByPath, InitializeTenancyByRequestData,
    InitializeTenancyBySubdomain,
};
pub use not_found::{NotFound, TenantNotFoundHandler};
pub use origin::OriginResolver;
pub use path::PathResolver;
pub use request_data::RequestDataResolver;
pub use resolver::{Resolver, ResolverRegistry};
pub use strategy::IdentificationStrategy;
pub use subdomain::SubdomainResolver;

use crate::error::TenancyError;
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// Find the tenant a request belongs to with `strategy`'s resolver.
///
/// Returns `Ok(None)` for a central request.
///
/// # Errors
///
/// Fails with [`TenancyError::TenantCouldNotBeIdentified`] when the request names a tenant that
/// doesn't exist or is still pending, and when the tenants can't be read.
pub async fn identify(
    tenancy: &Tenancy,
    strategy: IdentificationStrategy,
    request: &Request,
) -> laravel::Result<Option<Tenant>> {
    let resolver = tenancy.resolvers().get(strategy).ok_or_else(|| {
        laravel::Error::msg(format!("no resolver is registered for `{strategy}`"))
    })?;
    let Some(identifier) = resolver.identifier(request, tenancy.config()) else {
        return Ok(None);
    };
    match resolver.resolve(tenancy, &identifier).await? {
        Some(tenant) if !tenant.is_pending() => Ok(Some(tenant)),
        _ => Err(TenancyError::TenantCouldNotBeIdentified {
            by: strategy,
            value: identifier,
        }
        .into()),
    }
}
