//! `tenants:list`.

use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::tenancy::Tenancy;

/// List the tenants and their domains.
#[command("tenants:list")]
pub async fn list(
    /// Also list tenants waiting in the pending pool.
    #[arg(long)]
    pending: bool,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<()> {
    let tenants = if pending {
        tenancy.all_with_pending().await?
    } else {
        tenancy.all().await?
    };
    let mut rows = Vec::new();
    for tenant in tenants {
        let domains = tenancy.domains(&tenant.id).await?;
        let domains: Vec<String> = domains.into_iter().map(|domain| domain.domain).collect();
        rows.push([
            tenant.id.clone(),
            domains.join(", "),
            tenant.status().to_string(),
        ]);
    }
    console.table(["ID", "Domains", "Status"], rows);
    Ok(())
}
