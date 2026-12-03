//! Route middleware that keeps central and tenant routes apart.

use laravel::http::{Middleware, Next, Request, Response};

use super::IdentificationStrategy;
use crate::error::TenancyError;
use crate::tenant::context;

/// Answers `404` unless a tenant is active. [`routes::tenant`](crate::routes::tenant) attaches
/// it, so tenant routes never run in the central application.
#[derive(Debug, Clone, Copy, Default)]
pub struct PreventAccessFromCentralDomains;

impl Middleware for PreventAccessFromCentralDomains {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if context::current().is_none() {
            return Err(TenancyError::CentralDomainAccess.into());
        }
        Ok(next.run(request).await)
    }
}

/// Another name for [`PreventAccessFromCentralDomains`].
pub type RequireTenant = PreventAccessFromCentralDomains;

/// Answers `404` unless the request is on a central domain and no tenant is active.
/// [`routes::central`](crate::routes::central) attaches it.
#[derive(Debug, Clone, Copy, Default)]
pub struct CentralDomainsOnly;

impl Middleware for CentralDomainsOnly {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if let Some(tenant) = context::current() {
            return Err(TenancyError::TenantDomainAccess(tenant.id.clone()).into());
        }
        let tenancy = crate::tenancy().await?;
        if !tenancy.config().is_central_domain(&request.host()) {
            return Err(TenancyError::TenantDomainAccess(request.host()).into());
        }
        Ok(next.run(request).await)
    }
}

/// Answers `404` when the request is on a host that is neither a central domain nor the domain
/// of the active tenant.
#[derive(Debug, Clone, Copy, Default)]
pub struct PreventAccessFromUnwantedDomains;

impl Middleware for PreventAccessFromUnwantedDomains {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let tenancy = crate::tenancy().await?;
        let host = request.host();
        if context::current().is_none() && !tenancy.config().is_central_domain(&host) {
            return Err(TenancyError::TenantCouldNotBeIdentified {
                by: IdentificationStrategy::Domain,
                value: host,
            }
            .into());
        }
        Ok(next.run(request).await)
    }
}
