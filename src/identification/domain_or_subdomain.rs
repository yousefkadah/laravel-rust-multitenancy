use futures_util::future::BoxFuture;
use laravel::http::Request;

use super::Resolver;
use crate::config::TenancyConfig;
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// [`IdentificationStrategy::DomainOrSubdomain`](super::IdentificationStrategy::DomainOrSubdomain),
/// the default: a subdomain label of a central domain when the host is one and the label is
/// registered, else the full host.
#[derive(Debug, Clone, Copy, Default)]
pub struct DomainOrSubdomainResolver;

impl Resolver for DomainOrSubdomainResolver {
    fn identifier(&self, request: &Request, config: &TenancyConfig) -> Option<String> {
        let host = request.host();
        (!config.is_central_domain(&host)).then_some(host)
    }

    fn resolve<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        host: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        Box::pin(async move {
            if let Some(label) = tenancy.config().subdomain_of_central(host)
                && let Some(tenant) = tenancy.find_by_domain(&label).await?
            {
                return Ok(Some(tenant));
            }
            tenancy.find_by_domain(host).await
        })
    }
}
