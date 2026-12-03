//! Automatic multi-tenancy for [Laravel Rust](https://crates.io/crates/laravel-rust).
//!
//! A **community package**, not affiliated with or endorsed by Laravel.
//!
//! Install the provider, put your routes in [`routes::central`] and [`routes::tenant`], and
//! ordinary application code is tenant-scoped: models, the query builder and `db::query!` use the
//! tenant's database, the default cache store prefixes keys per tenant, sessions are kept per
//! tenant, log lines carry the tenant, and queued work knows its tenant.
//!
//! ```ignore
//! use laravel::Application;
//!
//! Application::configure().with_providers(|providers| {
//!     providers.add(
//!         tenancy::TenancyServiceProvider::new()
//!             .tenant_migrations(laravel::db::migrations!("database/migrations/tenant")),
//!     );
//! });
//! ```
//!
//! See the [guide](https://yousefkadah.github.io/laravel-rust-multitenancy/) for everything else.

pub mod bootstrappers;
pub mod commands;
pub mod config;
pub mod database;
pub mod error;
pub mod events;
pub mod features;
pub mod identification;
pub mod lifecycle;
pub mod provider;
pub mod single_db;
pub(crate) mod support;
pub mod tenancy;
pub mod tenant;
#[cfg(feature = "testing")]
pub mod testing;

/// Shortcut for [`bootstrappers::filesystem`]: tenant-scoped disks, `tenancy::storage::put(..)`.
pub use crate::bootstrappers::filesystem as storage;
/// Shortcut for [`bootstrappers::queue`]: `tenancy::queue::tenant_aware`.
pub use crate::bootstrappers::queue;
pub use crate::bootstrappers::{Bootstrapper, BootstrapperKind};
pub use crate::config::TenancyConfig;
pub use crate::database::{DatabaseDriver, PostgresMode};
pub use crate::error::TenancyError;
pub use crate::features::DownOptions;
pub use crate::identification::{IdentificationStrategy, routes};
pub use crate::lifecycle::{ExecutionMode, LifecycleStep};
pub use crate::provider::TenancyServiceProvider;
pub use crate::tenancy::{NewTenant, Tenancy};
pub use crate::tenant::context::{current, current_id, initialized};
pub use crate::tenant::{Domain, Tenant, TenantStatus};

/// The [`Tenancy`] service of the running application.
///
/// # Errors
///
/// Fails when the [`TenancyServiceProvider`] isn't installed.
pub async fn tenancy() -> laravel::Result<laravel::container::Inject<Tenancy>> {
    laravel::resolve::<Tenancy>().await
}

/// Run `future` as the tenant with the given ID. Shorthand for [`Tenancy::run_by_id`].
///
/// # Errors
///
/// Fails when the tenant doesn't exist or can't be initialized.
pub async fn run<F: std::future::Future>(tenant_id: &str, future: F) -> laravel::Result<F::Output> {
    tenancy().await?.run_by_id(tenant_id, future).await
}

/// Run `future` in the central application. Shorthand for [`Tenancy::central`].
///
/// # Errors
///
/// Fails when the [`TenancyServiceProvider`] isn't installed.
pub async fn central<F: std::future::Future>(future: F) -> laravel::Result<F::Output> {
    Ok(tenancy().await?.central(future).await)
}
