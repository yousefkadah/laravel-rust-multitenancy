//! The `redis` bootstrapper: Redis keys per tenant.
//!
//! Laravel Rust's Redis connections are shared by the whole application, so the package can't
//! re-prefix them. With `redis` in `TENANCY_BOOTSTRAPPERS`, wrap the keys you use with [`key`]
//! and they get the tenant's prefix (`TENANCY_CACHE_PREFIX`, `tenant_<id>_`) while a tenant is
//! active:
//!
//! ```no_run
//! // In tenant `acme`: `tenant_acme_leaderboard`.
//! let key = tenancy::bootstrappers::redis::key("leaderboard");
//! ```
//!
//! The default cache store, and with it Redis-backed caching, is already prefixed by the
//! [`cache`](super::cache) bootstrapper.

use super::{Bootstrapper, BootstrapperKind};
use crate::config::TenancyConfig;

/// See the [module documentation](self).
#[derive(Debug, Clone, Copy, Default)]
pub struct RedisBootstrapper;

impl Bootstrapper for RedisBootstrapper {
    fn name(&self) -> &'static str {
        BootstrapperKind::Redis.as_str()
    }
}

/// The active tenant's Redis key prefix, or `None` in the central application and while the
/// `redis` bootstrapper is off.
#[must_use]
pub fn prefix() -> Option<String> {
    let tenant = crate::tenant::context::current()?;
    let config = laravel::config();
    let config = config.get::<TenancyConfig>()?;
    config
        .bootstraps(BootstrapperKind::Redis)
        .then(|| config.cache_prefix_for(&tenant.id))
}

/// `key` with the active tenant's prefix. Unchanged in the central application.
#[must_use]
pub fn key(key: &str) -> String {
    match prefix() {
        Some(prefix) => format!("{prefix}{key}"),
        None => key.to_owned(),
    }
}
