//! `tenants:domains`.

use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::tenancy::Tenancy;

/// List, add or remove tenant domains: `tenants:domains list [tenant]`,
/// `tenants:domains add <tenant> <domain>`, `tenants:domains remove <domain>`.
#[command("tenants:domains")]
pub async fn domains(
    /// `list`, `add` or `remove`.
    #[arg(default_value = "list")]
    action: String,
    /// The tenant (for `list` and `add`) or the domain (for `remove`).
    first: Option<String>,
    /// The domain to add.
    second: Option<String>,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<u8> {
    match action.as_str() {
        "list" => {
            let domains = match first {
                Some(id) => tenancy.domains(&id).await?,
                None => tenancy.all_domains().await?,
            };
            console.table(
                ["Domain", "Tenant"],
                domains
                    .into_iter()
                    .map(|domain| [domain.domain, domain.tenant_id]),
            );
            Ok(0)
        }
        "add" => {
            let (Some(id), Some(domain)) = (first, second) else {
                console.error("Usage: tenants:domains add <tenant> <domain>");
                return Ok(1);
            };
            let domain = tenancy.add_domain(&id, &domain).await?;
            console.success(format!("Added `{}` to tenant `{id}`.", domain.domain));
            Ok(0)
        }
        "remove" => {
            let Some(domain) = first else {
                console.error("Usage: tenants:domains remove <domain>");
                return Ok(1);
            };
            if tenancy.remove_domain(&domain).await? {
                console.success(format!("Removed `{domain}`."));
                Ok(0)
            } else {
                console.error(format!("No tenant has the domain `{domain}`."));
                Ok(1)
            }
        }
        other => {
            console.error(format!(
                "Unknown action `{other}`: use list, add or remove."
            ));
            Ok(1)
        }
    }
}
