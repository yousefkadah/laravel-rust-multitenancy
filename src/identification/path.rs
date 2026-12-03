use futures_util::future::BoxFuture;
use laravel::http::Request;

use super::Resolver;
use crate::config::TenancyConfig;
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// [`IdentificationStrategy::Path`](super::IdentificationStrategy::Path): the tenant ID in the
/// `{tenant}` route parameter (`TENANCY_PATH_PARAMETER`). Routes without it are central.
#[derive(Debug, Clone, Copy, Default)]
pub struct PathResolver;

impl Resolver for PathResolver {
    fn identifier(&self, request: &Request, config: &TenancyConfig) -> Option<String> {
        request.route(&config.path_parameter).map(str::to_owned)
    }

    fn resolve<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        id: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        Box::pin(tenancy.find(id))
    }
}
