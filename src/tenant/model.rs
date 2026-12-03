//! The tenant model, as stored in the central `tenants` table.

use std::fmt;

use laravel::db::AnyRow;
use laravel::time::Timestamp;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::TenancyError;

/// Reserved `data` keys. Every key that starts with `tenancy_` belongs to the package.
pub mod keys {
    /// Overrides the derived tenant database name.
    pub const DB_NAME: &str = "tenancy_db_name";
    /// Names the connection the tenant's database copies instead of the template connection.
    pub const DB_CONNECTION: &str = "tenancy_db_connection";
    /// A database user of the tenant's own.
    pub const DB_USERNAME: &str = "tenancy_db_username";
    /// The password of `tenancy_db_username`.
    pub const DB_PASSWORD: &str = "tenancy_db_password";
    /// A database host of the tenant's own, optionally with `:port`.
    pub const DB_HOST: &str = "tenancy_db_host";
    /// `false` skips creating (and deleting) the tenant's database: it already exists.
    pub const CREATE_DATABASE: &str = "tenancy_create_database";
    /// Set while the tenant waits in the pending pool. Holds when it was created.
    pub const PENDING_SINCE: &str = "tenancy_pending_since";
    /// Set while the tenant is in maintenance mode.
    pub const MAINTENANCE: &str = "tenancy_maintenance";
}

/// What state a tenant is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TenantStatus {
    /// Serving requests.
    Active,
    /// Waiting in the pending pool for a sign-up to claim it.
    Pending,
    /// In maintenance mode: requests get a `503`.
    Maintenance,
}

impl TenantStatus {
    /// The status as it's shown, such as `active`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Pending => "pending",
            Self::Maintenance => "maintenance",
        }
    }
}

impl fmt::Display for TenantStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A tenant: one customer of a multi-tenant application.
///
/// The `id` is chosen by the application, such as `acme`, or generated as a lowercase UUIDv7. Any
/// other attribute lives in `data`, a JSON object. Keys that start with `tenancy_` are reserved
/// for the package (see [`keys`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tenant {
    /// The tenant's ID, such as `acme`.
    pub id: String,
    /// The tenant's custom attributes.
    #[serde(default)]
    pub data: Map<String, Value>,
    /// When the tenant was created.
    pub created_at: Option<Timestamp>,
    /// When the tenant was last updated.
    pub updated_at: Option<Timestamp>,
}

impl Tenant {
    /// A tenant that isn't stored yet.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            data: Map::new(),
            created_at: None,
            updated_at: None,
        }
    }

    /// Read one of the tenant's attributes as `T`.
    ///
    /// Returns `None` when the attribute is missing or doesn't decode into `T`.
    #[must_use]
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        self.data
            .get(key)
            .and_then(|value| serde_json::from_value(value.clone()).ok())
    }

    /// Read a string attribute.
    #[must_use]
    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.data.get(key).and_then(Value::as_str)
    }

    /// Set one of the tenant's attributes in memory. Save it with
    /// [`Tenancy::update`](crate::Tenancy::update).
    ///
    /// # Panics
    ///
    /// Panics when `value` can't be represented as JSON, such as a map with non-string keys.
    pub fn set(&mut self, key: impl Into<String>, value: impl Serialize) -> &mut Self {
        let value = serde_json::to_value(value).expect("a tenant attribute must serialize to JSON");
        self.data.insert(key.into(), value);
        self
    }

    /// Remove one of the tenant's attributes in memory.
    pub fn forget(&mut self, key: &str) -> Option<Value> {
        self.data.remove(key)
    }

    /// Whether the tenant waits in the pending pool.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        self.data.contains_key(keys::PENDING_SINCE)
    }

    /// Whether the tenant is in maintenance mode.
    #[must_use]
    pub fn is_down(&self) -> bool {
        self.data
            .get(keys::MAINTENANCE)
            .is_some_and(|value| !value.is_null())
    }

    /// Whether the tenant is active, pending or in maintenance mode.
    #[must_use]
    pub fn status(&self) -> TenantStatus {
        if self.is_pending() {
            TenantStatus::Pending
        } else if self.is_down() {
            TenantStatus::Maintenance
        } else {
            TenantStatus::Active
        }
    }

    /// Whether the package should create and delete this tenant's database.
    #[must_use]
    pub fn manages_database(&self) -> bool {
        self.get::<bool>(keys::CREATE_DATABASE).unwrap_or(true)
    }

    pub(crate) fn from_row(row: &AnyRow) -> laravel::Result<Self> {
        let data: Option<Value> = row.try_get("data")?;
        let data = match data {
            Some(Value::Object(map)) => map,
            // SQLite and some MySQL setups return JSON as text...
            Some(Value::String(text)) => serde_json::from_str(&text).unwrap_or_default(),
            _ => Map::new(),
        };

        Ok(Self {
            id: row.try_get("id")?,
            data,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    }
}

/// Check that a tenant ID is safe to use in database, schema, file and cache names.
///
/// IDs may contain ASCII letters, digits, `_` and `-`, and be 1 to 48 characters long.
///
/// # Errors
///
/// Returns [`TenancyError::InvalidTenantId`] otherwise.
pub fn validate_id(id: &str) -> Result<(), TenancyError> {
    let valid = !id.is_empty()
        && id.len() <= 48
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    if valid {
        Ok(())
    } else {
        Err(TenancyError::InvalidTenantId(id.to_owned()))
    }
}

/// The current time, truncated to whole seconds so it reads back the same from every database.
pub(crate) fn now() -> Timestamp {
    let now = laravel::now().timestamp();
    Timestamp::from_second(now.as_second()).unwrap_or(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_validated() {
        assert!(validate_id("acme").is_ok());
        assert!(validate_id("acme_2-b").is_ok());
        assert!(validate_id(&uuid::Uuid::now_v7().to_string()).is_ok());
        for bad in ["", "a b", "a;drop", "acme.com", "ü", &"x".repeat(49)] {
            assert!(validate_id(bad).is_err(), "{bad} should be invalid");
        }
    }

    #[test]
    fn attributes_round_trip() {
        let mut tenant = Tenant::new("acme");
        tenant.set("plan", "pro").set("seats", 5);
        assert_eq!(tenant.get_str("plan"), Some("pro"));
        assert_eq!(tenant.get::<u32>("seats"), Some(5));
        assert!(tenant.manages_database());
        tenant.set(keys::CREATE_DATABASE, false);
        assert!(!tenant.manages_database());
        assert!(!tenant.is_pending() && !tenant.is_down());
        assert_eq!(tenant.status(), TenantStatus::Active);
        tenant.set(keys::MAINTENANCE, serde_json::json!({}));
        assert_eq!(tenant.status(), TenantStatus::Maintenance);
    }
}
