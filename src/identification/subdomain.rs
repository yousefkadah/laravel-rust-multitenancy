use futures_util::future::BoxFuture;
use laravel::http::Request;

use super::Resolver;
use crate::config::TenancyConfig;
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// [`IdentificationStrategy::Subdomain`](super::IdentificationStrategy::Subdomain): the first
/// label of a subdomain of a central domain, such as `acme` in `acme.example.com`, matched
/// against the subdomain labels in the `domains` table. Other hosts match no tenant.
#[derive(Debug, Clone, Copy, Default)]
pub struct SubdomainResolver;

impl Resolver for SubdomainResolver {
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
            match tenancy.config().subdomain_of_central(host) {
                Some(label) => tenancy.find_by_domain(&label).await,
                None => Ok(None),
            }
        })
    }
}
