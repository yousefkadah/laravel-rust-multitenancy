//! Bootstrappers: what changes while code runs as a tenant.
//!
//! The built-in bootstrappers are switched on and off by name with `TENANCY_BOOTSTRAPPERS`:
//!
//! | Name | While a tenant is active |
//! | --- | --- |
//! | `database` | The tenant's connection is the default connection, so models, the query builder and `db::query!` use it |
//! | `cache` | Every key of the default cache store gets the tenant's prefix (`TENANCY_CACHE_PREFIX`) |
//! | `filesystem` | [`tenancy::storage`](crate::storage) disks are rooted in the tenant's own directory |
//! | `queue` | Jobs, listeners and workflows dispatched by the tenant carry it to the worker |
//!
//! An application adds its own with [`TenancyServiceProvider::bootstrapper`](crate::TenancyServiceProvider::bootstrapper):
//!
//! ```no_run
//! use futures_util::future::BoxFuture;
//! use tenancy::{Bootstrapper, Tenant};
//!
//! struct SearchIndexPrefix;
//!
//! impl Bootstrapper for SearchIndexPrefix {
//!     fn name(&self) -> &'static str {
//!         "search"
//!     }
//!
//!     fn bootstrap<'a>(&'a self, tenant: &'a Tenant) -> BoxFuture<'a, laravel::Result<()>> {
//!         Box::pin(async move {
//!             tracing::debug!(tenant = %tenant.id, "Searching the tenant's index");
//!             Ok(())
//!         })
//!     }
//! }
//! ```

use futures_util::future::BoxFuture;

use crate::tenant::Tenant;

mod kind;

pub use kind::BootstrapperKind;

/// The built-in bootstrapper names, in the order they run.
pub const BUILT_IN: [&str; 4] = ["database", "cache", "filesystem", "queue"];

/// Something that prepares the application for a tenant, and undoes it afterwards.
///
/// `bootstrap` runs before the tenant's code and `revert` after it, also when the code fails.
/// Both run inside every [`Tenancy::run`](crate::Tenancy::run) and every identified request, so
/// keep them fast.
pub trait Bootstrapper: Send + Sync + 'static {
    /// A short name for logs and errors.
    fn name(&self) -> &'static str;

    /// Prepare the application for `tenant`.
    ///
    /// # Errors
    ///
    /// An error stops the tenant's code from running, and is returned to the caller.
    fn bootstrap<'a>(&'a self, tenant: &'a Tenant) -> BoxFuture<'a, laravel::Result<()>>;

    /// Undo [`bootstrap`](Self::bootstrap).
    ///
    /// # Errors
    ///
    /// Errors are reported, not returned: the tenant's code already ran.
    fn revert<'a>(&'a self, tenant: &'a Tenant) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = tenant;
        Box::pin(async { Ok(()) })
    }
}
