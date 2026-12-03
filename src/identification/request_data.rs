use futures_util::future::BoxFuture;
use laravel::http::Request;

use super::Resolver;
use super::request::header_or_query;
use crate::config::TenancyConfig;
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// [`IdentificationStrategy::RequestData`](super::IdentificationStrategy::RequestData): the
/// tenant ID in the `X-Tenant` header (`TENANCY_HEADER`), else the `?tenant=` query parameter
/// (`TENANCY_QUERY_PARAMETER`). Requests with neither are central.
#[derive(Debug, Clone, Copy, Default)]
pub struct RequestDataResolver;

impl Resolver for RequestDataResolver {
    fn identifier(&self, request: &Request, config: &TenancyConfig) -> Option<String> {
        header_or_query(request, &config.header, &config.query_parameter)
    }

    fn resolve<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        id: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        Box::pin(tenancy.find(id))
    }
}
