//! `tenants:migrate-fresh`.

use laravel::console::{Console, command};
use laravel::container::Inject;

use super::each;
use crate::tenancy::Tenancy;

/// Drop every table in every tenant database, then run the tenant migrations.
#[command("tenants:migrate-fresh")]
pub async fn migrate_fresh(
    /// Only these tenants, comma separated.
    #[arg(long, value_delimiter = ',')]
    tenants: Vec<String>,
    /// Keep going when a tenant fails.
    #[arg(long)]
    skip_failing: bool,
    /// Migrate this many tenants at once.
    #[arg(long, default_value_t = 1)]
    parallel: usize,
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
                Ok(format!(
                    "{} migration(s)",
                    tenancy.migrate_fresh(&tenant).await?
                ))
            }
        },
    )
    .await
}
