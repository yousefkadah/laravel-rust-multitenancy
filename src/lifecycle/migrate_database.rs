use futures_util::future::BoxFuture;
use laravel::{db, event};
use laravel_db::db::migrations::Migrator;

use super::{LifecycleJob, LifecycleStep};
use crate::config::TenancyConfig;
use crate::events::{DatabaseMigrated, MigratingDatabase};
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// Run the tenant migrations that haven't run on the tenant's database. Runs when
/// `TENANCY_MIGRATE_DATABASE` is true.
#[derive(Debug, Clone, Copy, Default)]
pub struct MigrateDatabase;

impl LifecycleJob for MigrateDatabase {
    fn name(&self) -> &'static str {
        LifecycleStep::MigrateDatabase.as_str()
    }

    fn should_run(&self, _tenant: &Tenant, config: &TenancyConfig) -> bool {
        config.runs(LifecycleStep::MigrateDatabase)
    }

    fn run<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        tenant: &'a Tenant,
    ) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move { migrate(tenancy, tenant).await.map(|_| ()) })
    }
}

/// Run the pending tenant migrations. Returns how many ran.
pub(crate) async fn migrate(tenancy: &Tenancy, tenant: &Tenant) -> laravel::Result<usize> {
    event::dispatch(MigratingDatabase {
        tenant: tenant.clone(),
    })
    .await?;
    let ran = tenancy
        .run_quietly(tenant, async {
            let migrator = Migrator {
                connection: db::default_connection()?,
                migrations: tenancy.migrations(),
            };
            migrator
                .migrate(|name| tracing::debug!(migration = name, "Migrating the tenant"))
                .await
        })
        .await??;
    event::dispatch(DatabaseMigrated {
        tenant: tenant.clone(),
    })
    .await?;
    Ok(ran)
}

/// Drop every table in the tenant's database, then run every tenant migration.
pub(crate) async fn migrate_fresh(tenancy: &Tenancy, tenant: &Tenant) -> laravel::Result<usize> {
    tenancy
        .run_quietly(tenant, async {
            let connection = db::default_connection()?;
            laravel_db::db::migrations::database::drop_all(&connection).await
        })
        .await??;
    migrate(tenancy, tenant).await
}
