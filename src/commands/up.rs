//! `tenants:up`.

use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::tenancy::Tenancy;

/// Bring tenants out of maintenance mode.
#[command("tenants:up")]
pub async fn up(
    /// Only these tenants, comma separated. Every tenant when omitted.
    #[arg(long, value_delimiter = ',')]
    tenants: Vec<String>,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<()> {
    for tenant in tenancy.select(&tenants).await? {
        tenancy.up(&tenant.id).await?;
        console.success(format!("Tenant `{}` is up.", tenant.id));
    }
    Ok(())
}
