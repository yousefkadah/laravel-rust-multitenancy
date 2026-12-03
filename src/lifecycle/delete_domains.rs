use futures_util::future::BoxFuture;

use super::{LifecycleJob, LifecycleStep};
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// Delete the tenant's domains, dispatching `DomainDeleted` for each.
#[derive(Debug, Clone, Copy, Default)]
pub struct DeleteDomains;

impl LifecycleJob for DeleteDomains {
    fn name(&self) -> &'static str {
        LifecycleStep::DeleteDomains.as_str()
    }

    fn run<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        tenant: &'a Tenant,
    ) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            for domain in tenancy.domains(&tenant.id).await? {
                tenancy.remove_domain(&domain.domain).await?;
            }
            Ok(())
        })
    }
}
