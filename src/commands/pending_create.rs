//! `tenants:pending-create`.

use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::tenancy::Tenancy;

/// Create tenants into the pending pool, with their databases ready.
#[command("tenants:pending-create")]
pub async fn pending_create(
    /// How many pending tenants to create.
    #[arg(long, default_value_t = 5)]
    count: usize,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<()> {
    let created = tenancy.create_pending(count).await?;
    console.success(format!("Created {} pending tenant(s).", created.len()));
    Ok(())
}
