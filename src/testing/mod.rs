//! Helpers for testing tenant-aware applications. Enable the `testing` feature in your
//! `[dev-dependencies]`:
//!
//! ```toml
//! [dev-dependencies]
//! laravel-rust-multitenancy = { version = "0.1", features = ["testing"] }
//! ```
//!
//! ```no_run
//! # async fn example() -> laravel::Result<()> {
//! let tenant = tenancy::testing::create_tenant("acme", &["acme.localhost"]).await?;
//!
//! tenancy::testing::act_as(&tenant, async {
//!     // Code here runs as `acme`...
//! })
//! .await?;
//! # Ok(()) }
//! ```

use std::future::Future;

use crate::tenancy::NewTenant;
use crate::tenant::Tenant;

/// Create a tenant with domains, its database created and migrated.
///
/// # Errors
///
/// Fails as [`Tenancy::create`](crate::Tenancy::create) does.
pub async fn create_tenant(id: &str, domains: &[&str]) -> laravel::Result<Tenant> {
    let mut new = NewTenant::with_id(id);
    for domain in domains {
        new = new.domain(*domain);
    }
    crate::tenancy().await?.create(new).await
}

/// Run `future` as `tenant`.
///
/// # Errors
///
/// Fails as [`Tenancy::run`](crate::Tenancy::run) does.
pub async fn act_as<F: Future>(tenant: &Tenant, future: F) -> laravel::Result<F::Output> {
    crate::tenancy().await?.run(tenant, future).await
}

/// Delete every tenant and its database, for cleaning up after a test.
///
/// # Errors
///
/// Fails when a tenant can't be deleted.
pub async fn delete_all_tenants() -> laravel::Result<()> {
    let tenancy = crate::tenancy().await?;
    for tenant in tenancy.all_with_pending().await? {
        tenancy.delete(&tenant.id).await?;
    }
    Ok(())
}
