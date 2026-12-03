//! Bootstrappers: what changes while code runs as a tenant.
//!
//! The built-in bootstrappers, one per [`BootstrapperKind`] and one file each, are switched on
//! by name with `TENANCY_BOOTSTRAPPERS` (default `database,cache,filesystem,queue`):
//!
//! | Kind | While a tenant is active |
//! | --- | --- |
//! | [`database`] | The tenant's connection is the default connection, so models, the query builder and `db::query!` use it |
//! | [`cache`] | Every key of the default cache store gets the tenant's prefix (`TENANCY_CACHE_PREFIX`) |
//! | [`filesystem`] | [`tenancy::storage`](crate::storage) disks are rooted in the tenant's own directory |
//! | [`queue`] | Jobs, listeners and workflows dispatched by the tenant carry it to the worker |
//! | [`session`] | Database sessions are stored in the tenant's database instead of the central one |
//! | [`redis`] | [`redis::key`] prefixes Redis keys with the tenant |
//! | [`log`] | The tenant's code runs inside a `tracing` span that names the tenant |
//! | [`url`] | [`url::to`] builds absolute URLs on the tenant's domain |
//!
//! An application adds its own with
//! [`TenancyServiceProvider::bootstrapper`](crate::TenancyServiceProvider::bootstrapper), or
//! replaces a built-in one with
//! [`bootstrapper_for`](crate::TenancyServiceProvider::bootstrapper_for):
//!
//! ```no_run
//! use futures_util::future::BoxFuture;
//! use tenancy::bootstrappers::{Bootstrapper, TenantScope};
//!
//! struct SearchIndexPrefix;
//!
//! impl Bootstrapper for SearchIndexPrefix {
//!     fn name(&self) -> &'static str {
//!         "search"
//!     }
//!
//!     fn bootstrap<'a>(&'a self, scope: &'a mut TenantScope) -> BoxFuture<'a, laravel::Result<()>> {
//!         Box::pin(async move {
//!             tracing::debug!(tenant = %scope.tenant().id, "Searching the tenant's index");
//!             Ok(())
//!         })
//!     }
//! }
//! ```

pub mod cache;
pub mod database;
pub mod filesystem;
mod kind;
pub mod log;
pub mod queue;
pub mod redis;
mod registry;
mod scope;
pub mod session;
pub mod url;

use futures_util::future::BoxFuture;
use laravel::config::Config;
use laravel::container::Registrar;

pub use kind::BootstrapperKind;
pub use registry::BootstrapperRegistry;
pub use scope::TenantScope;

use crate::config::TenancyConfig;
use crate::tenant::Tenant;

/// Something that prepares the application for a tenant, and undoes it afterwards.
///
/// A bootstrapper takes part in three moments:
///
/// 1. [`configure`](Self::configure), once at startup, may change the application's
///    configuration, such as pointing the default cache store at a tenant-aware wrapper.
/// 2. [`register`](Self::register), once at startup, may register middleware, drivers or routes.
/// 3. [`bootstrap`](Self::bootstrap) runs before the tenant's code inside every
///    [`Tenancy::run`](crate::Tenancy::run) and every identified request, and
///    [`revert`](Self::revert) after it, also when the code fails. Keep them fast.
///
/// `bootstrap` changes the application through the [`TenantScope`] it gets, such as
/// [`use_connection`](TenantScope::use_connection), so the change covers exactly the tenant's
/// code and concurrent tenants never see each other's.
pub trait Bootstrapper: Send + Sync + 'static {
    /// A short name for logs and errors.
    fn name(&self) -> &'static str;

    /// Change the application's configuration at startup. Does nothing by default.
    fn configure(&self, config: &mut Config, tenancy: &TenancyConfig) {
        let _ = (config, tenancy);
    }

    /// Register middleware, drivers or routes at startup. Does nothing by default.
    fn register(&self, app: &mut Registrar, tenancy: &TenancyConfig) {
        let _ = (app, tenancy);
    }

    /// Prepare the application for `scope.tenant()`. Does nothing by default.
    ///
    /// # Errors
    ///
    /// An error stops the tenant's code from running, and is returned to the caller.
    fn bootstrap<'a>(&'a self, scope: &'a mut TenantScope) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = scope;
        Box::pin(async { Ok(()) })
    }

    /// Undo [`bootstrap`](Self::bootstrap). Does nothing by default.
    ///
    /// # Errors
    ///
    /// Errors are reported, not returned: the tenant's code already ran.
    fn revert<'a>(&'a self, tenant: &'a Tenant) -> BoxFuture<'a, laravel::Result<()>> {
        let _ = tenant;
        Box::pin(async { Ok(()) })
    }
}
