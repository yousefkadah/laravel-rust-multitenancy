//! Automatic multi-tenancy for [Laravel Rust](https://crates.io/crates/laravel-rust).
//!
//! A **community package**, not affiliated with or endorsed by Laravel.
//!
//! Install the provider, put your routes in [`routes::central`] and [`routes::tenant`], and
//! ordinary application code is tenant-scoped: models, the query builder and `db::query!` use the
//! tenant's database, the default cache store prefixes keys per tenant, sessions are kept per
//! tenant, log lines carry the tenant, and queued work knows its tenant.
//!
//! The crate has one module per concern, and every extension point is a trait with an
//! enum-keyed registry:
//!
//! | Module | Extension point | Keyed by |
//! | --- | --- | --- |
//! | [`tenant`] | [`TenantRepository`](tenant::TenantRepository), [`IdGenerator`](tenant::IdGenerator) | — |
//! | [`identification`] | [`Resolver`](identification::Resolver), [`TenantNotFoundHandler`](identification::TenantNotFoundHandler) | [`IdentificationStrategy`] |
//! | [`bootstrappers`] | [`Bootstrapper`] | [`BootstrapperKind`] |
//! | [`database`] | [`DatabaseManager`](database::DatabaseManager) | [`DatabaseDriver`] |
//! | [`lifecycle`] | [`LifecycleJob`](lifecycle::LifecycleJob) | [`LifecycleStep`] |
//! | [`features`] | [`Feature`](features::Feature) | — |
//!
//! [`events`], [`single_db`], [`commands`] and [`testing`](crate#testing) (behind the `testing`
//! feature) complete it; [`TenancyServiceProvider`] wires everything together.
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

pub use crate::bootstrappers::{Bootstrapper, BootstrapperKind};
pub use crate::config::TenancyConfig;
pub use crate::database::{DatabaseDriver, PostgresMode};
pub use crate::error::TenancyError;
pub use crate::features::DownOptions;
pub use crate::identification::IdentificationStrategy;
pub use crate::lifecycle::{ExecutionMode, LifecycleStep};
pub use crate::provider::TenancyServiceProvider;
pub use crate::tenancy::{NewTenant, Tenancy};
pub use crate::tenant::context::{current, current_id, initialized};
pub use crate::tenant::{Domain, Tenant, TenantStatus};

/// Route groups for the central application and for tenants: `tenancy::routes::central(..)`,
/// `tenancy::routes::tenant(..)`, `tenancy::routes::universal(..)`.
pub use crate::identification::routes;

/// Tenant-scoped disks: `tenancy::storage::put(..)`. Shortcut for
/// [`bootstrappers::filesystem`].
pub use crate::bootstrappers::filesystem as storage;

/// Tenant-aware jobs: `tenancy::queue::tenant_aware`. Shortcut for [`bootstrappers::queue`].
pub use crate::bootstrappers::queue;

/// The everyday types and the extension traits, for a glob import:
///
/// ```no_run
/// use tenancy::prelude::*;
///
/// # async fn example(tenancy: &Tenancy) -> laravel::Result<()> {
/// let tenant: Tenant = tenancy.create(NewTenant::with_id("acme")).await?;
/// assert_eq!(current_id(), None);
/// # Ok(()) }
/// ```
pub mod prelude {
    pub use crate::bootstrappers::{Bootstrapper, BootstrapperKind, TenantScope};
    pub use crate::database::{DatabaseDriver, DatabaseManager};
    pub use crate::features::Feature;
    pub use crate::identification::{IdentificationStrategy, Resolver, TenantNotFoundHandler};
    pub use crate::lifecycle::LifecycleJob;
    pub use crate::single_db::BelongsToTenant;
    pub use crate::tenant::{IdGenerator, TenantRepository};
    pub use crate::{
        Domain, NewTenant, Tenancy, TenancyError, TenancyServiceProvider, Tenant, current,
        current_id, initialized,
    };
}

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
