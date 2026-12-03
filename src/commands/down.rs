//! `tenants:down`.

use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::features::DownOptions;
use crate::tenancy::Tenancy;

/// Put tenants into maintenance mode: their requests get a `503`.
#[command("tenants:down")]
pub async fn down(
    /// Only these tenants, comma separated. Every tenant when omitted.
    #[arg(long, value_delimiter = ',')]
    tenants: Vec<String>,
    /// A secret that lets you through with `?bypass=<secret>`.
    #[arg(long)]
    secret: Option<String>,
    /// The message to show.
    #[arg(long)]
    message: Option<String>,
    /// Seconds after which clients should retry.
    #[arg(long)]
    retry: Option<u64>,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<()> {
    for tenant in tenancy.select(&tenants).await? {
        let options = DownOptions {
            secret: secret.clone(),
            message: message.clone(),
            retry,
        };
        tenancy.down(&tenant.id, options).await?;
        console.success(format!("Tenant `{}` is down for maintenance.", tenant.id));
    }
    Ok(())
}
