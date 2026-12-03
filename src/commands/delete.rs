//! `tenants:delete`.

use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::tenancy::Tenancy;

/// Delete a tenant, its domains and (unless turned off) its database.
#[command("tenants:delete")]
pub async fn delete(
    /// The tenants to delete.
    #[arg(required = true)]
    ids: Vec<String>,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<()> {
    for id in ids {
        tenancy.delete(&id).await?;
        console.success(format!("Deleted tenant `{id}`."));
    }
    Ok(())
}
