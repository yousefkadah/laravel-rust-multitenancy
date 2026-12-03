//! The `tenancy:*` and `tenants:*` console commands, one file each. The names and flags match
//! the sibling package for Laravel Go. Commands register themselves when the crate is linked.
//!
//! | Command | File |
//! | --- | --- |
//! | `tenancy:install` | `install.rs` |
//! | `tenants:list` | `list.rs` |
//! | `tenants:create` | `create.rs` |
//! | `tenants:delete` | `delete.rs` |
//! | `tenants:migrate` | `migrate.rs` |
//! | `tenants:migrate-fresh` | `migrate_fresh.rs` |
//! | `tenants:rollback` | `rollback.rs` |
//! | `tenants:seed` | `seed.rs` |
//! | `tenants:run` | `run.rs` |
//! | `tenants:down` | `down.rs` |
//! | `tenants:up` | `up.rs` |
//! | `tenants:pending-create` | `pending_create.rs` |
//! | `tenants:pending-clear` | `pending_clear.rs` |
//! | `tenants:domains` | `domains.rs` |

mod create;
mod delete;
mod domains;
mod down;
mod install;
mod list;
mod migrate;
mod migrate_fresh;
mod pending_clear;
mod pending_create;
mod rollback;
mod run;
mod seed;
mod up;

use std::future::Future;

use futures_util::stream::{self, StreamExt};
use laravel::console::Console;

use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// Run `work` for each selected tenant, `parallel` at a time, printing one line per tenant.
/// Returns the exit code: `1` when a tenant failed.
pub(crate) async fn each<F, Fut>(
    console: &mut Console,
    tenancy: &Tenancy,
    ids: &[String],
    skip_failing: bool,
    parallel: usize,
    verb: &str,
    work: F,
) -> laravel::Result<u8>
where
    F: Fn(Tenant) -> Fut,
    Fut: Future<Output = laravel::Result<String>>,
{
    let tenants = tenancy.select(ids).await?;
    if tenants.is_empty() {
        console.info("No tenants.");
        return Ok(0);
    }
    let results: Vec<(String, laravel::Result<String>)> = stream::iter(tenants)
        .map(|tenant| {
            let id = tenant.id.clone();
            let future = work(tenant);
            async move { (id, future.await) }
        })
        .buffered(parallel.max(1))
        .collect()
        .await;

    let mut failed = false;
    for (id, result) in results {
        match result {
            Ok(message) => console.success(format!("{verb} tenant `{id}`: {message}")),
            Err(error) => {
                failed = true;
                console.error(format!("{verb} tenant `{id}` failed: {error}"));
                if !skip_failing {
                    return Ok(1);
                }
            }
        }
    }
    Ok(u8::from(failed && !skip_failing))
}
