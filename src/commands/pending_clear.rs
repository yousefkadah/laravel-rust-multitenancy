//! `tenants:pending-clear`.

use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::tenancy::Tenancy;

/// Delete every tenant in the pending pool.
#[command("tenants:pending-clear")]
pub async fn pending_clear(console: &mut Console, tenancy: Inject<Tenancy>) -> laravel::Result<()> {
    let cleared = tenancy.clear_pending().await?;
    console.success(format!("Deleted {cleared} pending tenant(s)."));
    Ok(())
}
