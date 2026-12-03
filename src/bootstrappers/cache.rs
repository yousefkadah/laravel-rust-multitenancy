//! The `cache` bootstrapper: the application's default cache store, with every key prefixed by
//! the active tenant.
//!
//! At startup the bootstrapper wraps the default store (`CACHE_STORE`) in a store named `tenancy`
//! and makes that the default. The wrapper forwards every operation to the original store, adding
//! `TENANCY_CACHE_PREFIX` (`tenant_%tenant%_`) to the key while a tenant is active. So
//! `laravel::cache::get`, `remember`, `lock`, rate limiting, and the `cache` session driver are
//! per tenant without any change to the application:
//!
//! ```no_run
//! # async fn example() -> laravel::Result<()> {
//! // In tenant `acme`, this reads `tenant_acme_dashboard:stats`.
//! let stats: Option<u64> = laravel::cache::get("dashboard:stats").await?;
//! # Ok(()) }
//! ```
//!
//! Named stores (`laravel::cache::store("redis")`) stay shared. Two things work differently in a
//! tenant:
//!
//! - `flush` empties the whole underlying store, because stores can't list keys by prefix.
//! - Locks are kept as cache values under `lock:` keys, using the store's atomic `add`.

use std::fmt;
use std::time::Duration;

use laravel::cache::{Repository, Store};
use laravel::config::Config;
use laravel::container::Registrar;
use serde_json::Value;

use super::{Bootstrapper, BootstrapperKind};
use crate::config::TenancyConfig;

/// See the [module documentation](self).
#[derive(Debug, Clone, Copy, Default)]
pub struct CacheBootstrapper;

impl Bootstrapper for CacheBootstrapper {
    fn name(&self) -> &'static str {
        BootstrapperKind::Cache.as_str()
    }

    fn configure(&self, config: &mut Config, tenancy: &TenancyConfig) {
        if tenancy.cache_wrap_default {
            wrap_default(config);
        }
    }

    fn register(&self, app: &mut Registrar, _tenancy: &TenancyConfig) {
        app.cache().extend(STORE, |_app, definition| async move {
            let inner = definition
                .settings::<TenantCacheSettings>()
                .map(|settings| settings.inner.clone())?;
            Ok(TenantStore::new(inner))
        });
    }
}

/// The name of the wrapping store and its driver.
pub const STORE: &str = "tenancy";

/// The settings of the `tenancy` store: which store it wraps.
#[derive(Debug, Clone)]
pub struct TenantCacheSettings {
    /// The wrapped store's name, such as `database`.
    pub inner: String,
}

/// The `tenancy` cache store. See the [module documentation](self).
pub struct TenantStore {
    inner: String,
}

impl fmt::Debug for TenantStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TenantStore")
            .field("inner", &self.inner)
            .finish()
    }
}

/// The cache prefix of the active tenant, or `None` in the central application or while the
/// `cache` bootstrapper is off.
#[must_use]
pub fn prefix() -> Option<String> {
    let tenant = crate::tenant::context::current()?;
    let config = laravel::config();
    let config = config.get::<TenancyConfig>()?;
    config
        .bootstraps(BootstrapperKind::Cache)
        .then(|| config.cache_prefix_for(&tenant.id))
}

impl TenantStore {
    /// Wrap the store named `inner`.
    #[must_use]
    pub fn new(inner: impl Into<String>) -> Self {
        Self {
            inner: inner.into(),
        }
    }

    fn store(&self) -> laravel::Result<Repository> {
        laravel::cache::store(&self.inner)
    }

    fn key(key: &str) -> String {
        match prefix() {
            Some(prefix) => format!("{prefix}{key}"),
            None => key.to_owned(),
        }
    }

    fn lock_key(name: &str) -> String {
        Self::key(&format!("lock:{name}"))
    }
}

/// Decode a value the outer repository encoded, so the inner repository stores the same JSON.
fn decode(value: &str) -> laravel::Result<Value> {
    serde_json::from_str(value)
        .map_err(|error| laravel::Error::msg(format!("a cached value isn't JSON: {error}")))
}

fn encode(value: Option<Value>) -> laravel::Result<Option<String>> {
    value
        .map(|value| serde_json::to_string(&value))
        .transpose()
        .map_err(|error| laravel::Error::msg(error.to_string()))
}

/// Keep "forever" TTLs within what every store and clock can represent.
fn ttl(ttl: Duration) -> Duration {
    ttl.min(Duration::from_secs(60 * 60 * 24 * 365 * 50))
}

impl Store for TenantStore {
    async fn get(&self, key: &str) -> laravel::Result<Option<String>> {
        encode(self.store()?.get::<Value>(&Self::key(key)).await?)
    }

    async fn put(&self, key: &str, value: String, duration: Duration) -> laravel::Result<()> {
        self.store()?
            .put(&Self::key(key), decode(&value)?, ttl(duration))
            .await
    }

    async fn add(&self, key: &str, value: String, duration: Duration) -> laravel::Result<bool> {
        self.store()?
            .add(&Self::key(key), decode(&value)?, ttl(duration))
            .await
    }

    async fn increment(&self, key: &str, by: i64) -> laravel::Result<Option<i64>> {
        self.store()?.increment(&Self::key(key), by).await
    }

    async fn forget(&self, key: &str) -> laravel::Result<bool> {
        self.store()?.forget(&Self::key(key)).await
    }

    async fn flush(&self) -> laravel::Result<()> {
        if let Some(prefix) = prefix() {
            tracing::warn!(
                prefix,
                "Flushing the cache inside a tenant empties the whole store"
            );
        }
        self.store()?.flush().await
    }

    async fn increment_or_add(
        &self,
        key: &str,
        by: i64,
        duration: Duration,
    ) -> laravel::Result<i64> {
        self.store()?
            .increment_or_add(&Self::key(key), by, ttl(duration))
            .await
    }

    async fn touch(&self, key: &str, duration: Duration) -> laravel::Result<bool> {
        self.store()?.touch(&Self::key(key), ttl(duration)).await
    }

    async fn prune(&self) -> laravel::Result<bool> {
        self.store()?.prune().await
    }

    async fn compare_and_swap(
        &self,
        key: &str,
        current: Option<&str>,
        new: String,
        duration: Duration,
    ) -> laravel::Result<bool> {
        let store = self.store()?;
        let prefixed = Self::key(key);
        let guard = format!("{prefixed}:tenancy-cas");
        let owner = uuid::Uuid::now_v7().simple().to_string();

        let mut acquired = false;
        for _ in 0..400 {
            if store.add(&guard, &owner, Duration::from_secs(5)).await? {
                acquired = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        if !acquired {
            return Ok(false);
        }

        let result = async {
            let stored = encode(store.get::<Value>(&prefixed).await?)?;
            let matches = match (stored.as_deref(), current) {
                (None, None) => true,
                (Some(stored), Some(current)) => decode(stored)? == decode(current)?,
                _ => false,
            };
            if matches {
                store.put(&prefixed, decode(&new)?, ttl(duration)).await?;
            }
            Ok::<_, laravel::Error>(matches)
        }
        .await;
        let _ = store.forget(&guard).await;
        result
    }

    async fn acquire_lock(
        &self,
        name: &str,
        owner: &str,
        duration: Duration,
    ) -> laravel::Result<bool> {
        self.store()?
            .add(&Self::lock_key(name), owner, ttl(duration))
            .await
    }

    async fn release_lock(&self, name: &str, owner: &str) -> laravel::Result<bool> {
        let store = self.store()?;
        let key = Self::lock_key(name);
        if store.get::<String>(&key).await?.as_deref() == Some(owner) {
            return store.forget(&key).await;
        }
        Ok(false)
    }

    async fn force_release_lock(&self, name: &str) -> laravel::Result<()> {
        self.store()?
            .forget(&Self::lock_key(name))
            .await
            .map(|_| ())
    }

    async fn refresh_lock(
        &self,
        name: &str,
        owner: &str,
        duration: Duration,
    ) -> laravel::Result<bool> {
        let store = self.store()?;
        let key = Self::lock_key(name);
        if store.get::<String>(&key).await?.as_deref() == Some(owner) {
            store.put(&key, owner, ttl(duration)).await?;
            return Ok(true);
        }
        Ok(false)
    }

    async fn lock_owner(&self, name: &str) -> laravel::Result<Option<String>> {
        self.store()?.get::<String>(&Self::lock_key(name)).await
    }
}

/// Point the default cache store at the `tenancy` wrapper, when `TENANCY_CACHE_WRAP_DEFAULT` is
/// true.
fn wrap_default(config: &mut Config) {
    use laravel::config::cache::StoreConfig;

    let inner = config.cache.default.clone();
    if inner == STORE || !config.cache.stores.contains_key(&inner) {
        return;
    }
    config.cache.stores.insert(
        STORE.to_owned(),
        StoreConfig::custom(STORE)
            .settings(TenantCacheSettings { inner })
            .into(),
    );
    STORE.clone_into(&mut config.cache.default);
}
