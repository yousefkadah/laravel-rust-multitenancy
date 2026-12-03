//! `tenants:seed`.

use laravel::console::{Console, command};
use laravel::container::Inject;

use super::each;
use crate::tenancy::Tenancy;

/// Run the tenant seeder in every tenant database.
#[command("tenants:seed")]
pub async fn seed(
    /// Only these tenants, comma separated.
    #[arg(long, value_delimiter = ',')]
    tenants: Vec<String>,
    /// Keep going when a tenant fails.
    #[arg(long)]
    skip_failing: bool,
    /// Seed this many tenants at once.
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
        "Seeded",
        |tenant| {
            let tenancy = service.clone();
            async move {
                tenancy.seed(&tenant).await?;
                Ok("done".to_owned())
            }
        },
    )
    .await
}
