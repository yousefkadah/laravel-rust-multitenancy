use std::collections::BTreeSet;

use futures_util::future::BoxFuture;
use laravel::event;

use super::{LifecycleJob, LifecycleStep};
use crate::config::TenancyConfig;
use crate::events::{DatabaseSeeded, SeedingDatabase};
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// Run the tenant seeder on the tenant's database. Runs when `TENANCY_SEED_DATABASE` is true.
#[derive(Debug, Clone, Copy, Default)]
pub struct SeedDatabase;

impl LifecycleJob for SeedDatabase {
    fn name(&self) -> &'static str {
        LifecycleStep::SeedDatabase.as_str()
    }

    fn should_run(&self, _tenant: &Tenant, config: &TenancyConfig) -> bool {
        config.runs(LifecycleStep::SeedDatabase)
    }

    fn run<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        tenant: &'a Tenant,
    ) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(seed(tenancy, tenant))
    }
}

/// Run the registered tenant seeder as `tenant`.
pub(crate) async fn seed(tenancy: &Tenancy, tenant: &Tenant) -> laravel::Result<()> {
    let Some(seeder) = tenancy.seeder() else {
        return Err(laravel::Error::msg(
            "no tenant seeder is registered: call `tenant_seeder` on the TenancyServiceProvider",
        ));
    };
    event::dispatch(SeedingDatabase {
        tenant: tenant.clone(),
    })
    .await?;
    tenancy
        .run(tenant, async move {
            laravel_db::db::seeders::run(seeder(), BTreeSet::new(), None)
                .await
                .map(|_| ())
        })
        .await??;
    event::dispatch(DatabaseSeeded {
        tenant: tenant.clone(),
    })
    .await?;
    Ok(())
}
