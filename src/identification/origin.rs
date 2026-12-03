use futures_util::future::BoxFuture;
use laravel::http::Request;

use super::Resolver;
use super::request::origin_host;
use crate::config::TenancyConfig;
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// [`IdentificationStrategy::Origin`](super::IdentificationStrategy::Origin): the host of the
/// `Origin` header, matched like a domain. For single-page apps on the tenant's domain calling
/// a shared API. Requests without an `Origin`, or from a central domain, are central.
#[derive(Debug, Clone, Copy, Default)]
pub struct OriginResolver;

impl Resolver for OriginResolver {
    fn identifier(&self, request: &Request, config: &TenancyConfig) -> Option<String> {
        origin_host(request).filter(|host| !config.is_central_domain(host))
    }

    fn resolve<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        host: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        Box::pin(tenancy.find_by_domain(host))
    }
}
