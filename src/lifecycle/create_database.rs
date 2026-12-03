use futures_util::future::BoxFuture;
use laravel::event;

use super::{LifecycleJob, LifecycleStep};
use crate::config::TenancyConfig;
use crate::events::{CreatingDatabase, DatabaseCreated};
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// Create the tenant's database with its driver's
/// [`DatabaseManager`](crate::database::DatabaseManager), unless it exists. Runs when
/// `TENANCY_CREATE_DATABASE` is true and the tenant doesn't bring its own database
/// (`tenancy_create_database: false`).
#[derive(Debug, Clone, Copy, Default)]
pub struct CreateDatabase;

impl LifecycleJob for CreateDatabase {
    fn name(&self) -> &'static str {
        LifecycleStep::CreateDatabase.as_str()
    }

    fn should_run(&self, tenant: &Tenant, config: &TenancyConfig) -> bool {
        config.runs(LifecycleStep::CreateDatabase) && tenant.manages_database()
    }

    fn run<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        tenant: &'a Tenant,
    ) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let database = tenancy.database(tenant)?;
            event::dispatch(CreatingDatabase {
                tenant: tenant.clone(),
            })
            .await?;
            if !database.exists().await? {
                database.create().await?;
            }
            event::dispatch(DatabaseCreated {
                tenant: tenant.clone(),
            })
            .await?;
            Ok(())
        })
    }
}
