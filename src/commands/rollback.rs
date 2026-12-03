//! `tenants:rollback`.

use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::tenancy::Tenancy;

/// Roll back tenant migrations. Laravel Rust migrations are forward-only, so this explains how to
/// undo a change instead.
#[command("tenants:rollback")]
pub async fn rollback(
    /// Only these tenants, comma separated.
    #[arg(long, value_delimiter = ',')]
    tenants: Vec<String>,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<u8> {
    for tenant in tenancy.select(&tenants).await? {
        laravel::event::dispatch(crate::events::RollingBackDatabase { tenant }).await?;
    }
    console.error(
        "Laravel Rust migrations are forward-only: add a new tenant migration that undoes the change, \
         then run `tenants:migrate`. To start over, run `tenants:migrate-fresh`.",
    );
    Ok(1)
}
