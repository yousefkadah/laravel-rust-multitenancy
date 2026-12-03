use futures_util::future::BoxFuture;
use laravel::event;

use super::{LifecycleJob, LifecycleStep};
use crate::events::{DatabaseDeleted, DeletingDatabase};
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// Close the tenant's connection and drop its database. The drop runs when
/// `TENANCY_DELETE_DATABASE` is true and the tenant doesn't bring its own database.
#[derive(Debug, Clone, Copy, Default)]
pub struct DeleteDatabase;

impl LifecycleJob for DeleteDatabase {
    fn name(&self) -> &'static str {
        LifecycleStep::DeleteDatabase.as_str()
    }

    fn run<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        tenant: &'a Tenant,
    ) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let database = tenancy.database(tenant)?;
            tenancy.connections().forget(&database.connection);
            if !tenancy.config().runs(LifecycleStep::DeleteDatabase) || !tenant.manages_database() {
                return Ok(());
            }
            event::dispatch(DeletingDatabase {
                tenant: tenant.clone(),
            })
            .await?;
            database.delete().await?;
            event::dispatch(DatabaseDeleted {
                tenant: tenant.clone(),
            })
            .await?;
            Ok(())
        })
    }
}
