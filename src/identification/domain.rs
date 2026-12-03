use futures_util::future::BoxFuture;
use laravel::http::Request;

use super::Resolver;
use crate::config::TenancyConfig;
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// [`IdentificationStrategy::Domain`](super::IdentificationStrategy::Domain): the request's
/// full host, matched against the `domains` table. Central domains are central.
#[derive(Debug, Clone, Copy, Default)]
pub struct DomainResolver;

impl Resolver for DomainResolver {
    fn identifier(&self, request: &Request, config: &TenancyConfig) -> Option<String> {
        let host = request.host();
        (!config.is_central_domain(&host)).then_some(host)
    }

    fn resolve<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        host: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        Box::pin(tenancy.find_by_domain(host))
    }
}
