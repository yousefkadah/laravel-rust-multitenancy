//! Tenant config: settings that differ per tenant, read from the tenant's `data`.

/// A tenant setting from the active tenant's `data`, or `default` in the central application and
/// when the tenant doesn't set it. Use it for values that differ per tenant, such as a mail
/// sender name.
#[must_use]
pub fn setting<T: serde::de::DeserializeOwned>(key: &str, default: T) -> T {
    crate::tenant::context::current()
        .and_then(|tenant| tenant.get::<T>(key))
        .unwrap_or(default)
}
