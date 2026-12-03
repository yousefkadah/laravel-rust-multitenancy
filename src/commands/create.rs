//! `tenants:create`.

use laravel::console::{Console, command};
use laravel::container::Inject;
use serde_json::{Map, Value};

use crate::tenancy::{NewTenant, Tenancy};

/// Create a tenant: store it, then create, migrate and seed its database as configured.
#[command("tenants:create")]
pub async fn create(
    /// The tenant's ID, such as `acme`. Omit it to generate a UUID (or take a pending tenant).
    id: Option<String>,
    /// A domain or subdomain label for the tenant. Repeat it for several.
    #[arg(long = "domain")]
    domains: Vec<String>,
    /// Custom attributes as a JSON object, such as `{"plan":"pro"}`.
    #[arg(long)]
    data: Option<String>,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<()> {
    let data: Map<String, Value> = match data {
        Some(json) => serde_json::from_str(&json)
            .map_err(|error| laravel::Error::msg(format!("--data: {error}")))?,
        None => Map::new(),
    };
    let mut new = id
        .map_or_else(NewTenant::new, NewTenant::with_id)
        .data(data);
    for domain in domains {
        new = new.domain(domain);
    }
    let tenant = tenancy.create(new).await?;
    console.success(format!("Created tenant `{}`.", tenant.id));
    Ok(())
}
