//! `tenants:migrate`.

use laravel::console::{Console, command};
use laravel::container::Inject;

use super::each;
use crate::tenancy::Tenancy;

/// Run the tenant migrations in every tenant database (or the ones `--tenants` names).
#[command("tenants:migrate")]
pub async fn migrate(
    /// Only these tenants, comma separated.
    #[arg(long, value_delimiter = ',')]
    tenants: Vec<String>,
    /// Keep going when a tenant fails.
    #[arg(long)]
    skip_failing: bool,
    /// Migrate this many tenants at once.
    #[arg(long, default_value_t = 1)]
    parallel: usize,
    /// Drop every table first, as `tenants:migrate-fresh` does.
    #[arg(long)]
    fresh: bool,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<u8> {
    let service: Tenancy = (*tenancy).clone();
    each(
        console,
        &tenancy,
        &tenants,
        skip_failing,
        parallel,
        "Migrated",
        |tenant| {
            let tenancy = service.clone();
            async move {
                let ran = if fresh {
                    tenancy.migrate_fresh(&tenant).await?
                } else {
                    tenancy.migrate(&tenant).await?
                };
                Ok(format!("{ran} migration(s)"))
            }
        },
    )
    .await
}
