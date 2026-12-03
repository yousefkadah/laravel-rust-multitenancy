//! The middleware that identifies a request's tenant and runs the request as it.

use std::sync::Arc;

use laravel::http::{Middleware, Next, Request, Response};

use super::{IdentificationStrategy, identify};
use crate::error::TenancyError;
use crate::tenancy::Tenancy;
use crate::tenant::{Tenant, context};

/// Global middleware that identifies the tenant of every request with `TENANCY_IDENTIFICATION`
/// and runs the request as it. The provider registers it; you don't.
#[derive(Debug, Clone, Copy)]
pub struct IdentifyTenant {
    strategy: IdentificationStrategy,
}

impl IdentifyTenant {
    /// Identify requests with `strategy`.
    #[must_use]
    pub const fn new(strategy: IdentificationStrategy) -> Self {
        Self { strategy }
    }
}

impl Middleware for IdentifyTenant {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let tenancy = crate::tenancy().await?;
        match identify(&tenancy, self.strategy, &request).await {
            Ok(Some(tenant)) => initialize(&tenancy, tenant, request, next).await,
            Ok(None) => Ok(next.run(request).await),
            Err(error) => not_found(&tenancy, error, request).await,
        }
    }
}

/// Route middleware that identifies the tenant with one strategy, and requires one. Skipped
/// when a tenant is already active, such as one the global middleware identified.
async fn initialize_by(
    strategy: IdentificationStrategy,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if context::current().is_some() {
        return Ok(next.run(request).await);
    }
    let tenancy = crate::tenancy().await?;
    match identify(&tenancy, strategy, &request).await {
        Ok(Some(tenant)) => initialize(&tenancy, tenant, request, next).await,
        Ok(None) => Err(TenancyError::CentralDomainAccess.into()),
        Err(error) => not_found(&tenancy, error, request).await,
    }
}

/// Hand an identification failure to the [`TenantNotFoundHandler`](super::TenantNotFoundHandler).
async fn not_found(
    tenancy: &Tenancy,
    error: laravel::Error,
    request: Request,
) -> laravel::Result<Response> {
    match error.downcast_ref::<TenancyError>() {
        Some(missing @ TenancyError::TenantCouldNotBeIdentified { .. }) => {
            tenancy
                .not_found_handler()
                .handle(missing.clone(), request)
                .await
        }
        _ => Err(error),
    }
}

/// Run the rest of the request as `tenant`, unless maintenance mode stops it.
async fn initialize(
    tenancy: &Tenancy,
    tenant: Tenant,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let bypass_cookie = crate::features::maintenance::check(&tenant, &request)?;
    let response = tenancy
        .scoped(Arc::new(tenant), next.run(request), true, true)
        .await?;
    Ok(match bypass_cookie {
        Some(cookie) => response.with_header("set-cookie", cookie),
        None => response,
    })
}

macro_rules! initializers {
    ($( $(#[$meta:meta])* $name:ident => $strategy:expr ),* $(,)?) => { $(
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, Default)]
        pub struct $name;

        impl Middleware for $name {
            async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
                initialize_by($strategy, request, next).await
            }
        }
    )* };
}

initializers! {
    /// Identify the tenant by the request's full host, such as `acme.com`.
    InitializeTenancyByDomain => IdentificationStrategy::Domain,
    /// Identify the tenant by the subdomain of a central domain, such as `acme` in
    /// `acme.example.com`.
    InitializeTenancyBySubdomain => IdentificationStrategy::Subdomain,
    /// Identify the tenant by a subdomain of a central domain, or else by the full host.
    InitializeTenancyByDomainOrSubdomain => IdentificationStrategy::DomainOrSubdomain,
    /// Identify the tenant by the `{tenant}` route parameter.
    /// [`routes::tenant_path`](crate::routes::tenant_path) attaches it for you.
    InitializeTenancyByPath => IdentificationStrategy::Path,
    /// Identify the tenant by the `X-Tenant` header or the `?tenant=` query parameter.
    InitializeTenancyByRequestData => IdentificationStrategy::RequestData,
    /// Identify the tenant by the host of the `Origin` header, for SPAs calling an API.
    InitializeTenancyByOriginHeader => IdentificationStrategy::Origin,
}
