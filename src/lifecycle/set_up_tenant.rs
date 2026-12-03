use laravel::queue::{Queueable, job};

use crate::tenant::Tenant;

/// The create pipeline as a job, dispatched by [`Tenancy::create`](crate::Tenancy::create) when
/// `TENANCY_QUEUE_LIFECYCLE=true` ([`ExecutionMode::Queued`](super::ExecutionMode::Queued)):
/// create the database, migrate it and seed it.
#[derive(Queueable)]
pub struct SetUpTenant {
    /// The tenant to set up.
    pub tenant_id: String,
}

#[job(tries = 1)]
impl SetUpTenant {
    async fn handle(self) -> laravel::Result<()> {
        let tenancy = crate::tenancy().await?;
        let tenant = tenancy.find_or_fail(&self.tenant_id).await?;
        tenancy.set_up(&tenant).await
    }
}

pub(crate) async fn dispatch(tenant: &Tenant) -> laravel::Result<()> {
    SetUpTenant {
        tenant_id: tenant.id.clone(),
    }
    .dispatch()
    .await?;
    Ok(())
}
