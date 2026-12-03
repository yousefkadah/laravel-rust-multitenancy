//! Maintenance mode per tenant: [`Tenancy::down`](crate::Tenancy::down) and
//! [`Tenancy::up`](crate::Tenancy::up), the `tenants:down` / `tenants:up` commands, and the
//! check identification runs before a tenant's request.

use laravel::event;
use laravel::http::Request;
use serde_json::json;

use crate::error::TenancyError;
use crate::events::{TenantMaintenanceModeDisabled, TenantMaintenanceModeEnabled};
use crate::identification::request::{cookie, query_value};
use crate::tenancy::Tenancy;
use crate::tenant::{Tenant, keys, now};

/// The cookie that lets someone through a tenant's maintenance mode.
pub const BYPASS_COOKIE: &str = "tenancy_bypass";

/// Let a request through to a tenant in maintenance mode only with its secret: the bypass
/// cookie, or `?bypass=<secret>`, which sets the cookie. Returns the `Set-Cookie` value to send.
pub(crate) fn check(tenant: &Tenant, request: &Request) -> laravel::Result<Option<String>> {
    if !tenant.is_down() {
        return Ok(None);
    }
    let secret = tenant
        .data
        .get(keys::MAINTENANCE)
        .and_then(|maintenance| maintenance.get("secret"))
        .and_then(|secret| secret.as_str());
    match secret {
        Some(secret) if cookie(request, BYPASS_COOKIE).as_deref() == Some(secret) => Ok(None),
        Some(secret) if query_value(request, "bypass").as_deref() == Some(secret) => Ok(Some(
            format!("{BYPASS_COOKIE}={secret}; Path=/; HttpOnly; SameSite=Lax"),
        )),
        _ => Err(TenancyError::UnderMaintenance(tenant.id.clone()).into()),
    }
}

/// How [`Tenancy::down`](crate::Tenancy::down) puts a tenant into maintenance mode.
#[derive(Debug, Clone, Default)]
pub struct DownOptions {
    /// A secret that lets someone through: visiting any page with `?bypass=<secret>` sets a cookie
    /// that skips the maintenance page.
    pub secret: Option<String>,
    /// The message the `503` response shows.
    pub message: Option<String>,
    /// Seconds after which clients should retry, sent as `Retry-After`.
    pub retry: Option<u64>,
}

impl Tenancy {
    /// Put a tenant into maintenance mode: its requests get a `503` until [`up`](Self::up).
    ///
    /// # Errors
    ///
    /// Fails when the tenant doesn't exist.
    pub async fn down(&self, id: &str, options: DownOptions) -> laravel::Result<Tenant> {
        let mut tenant = self.find_or_fail(id).await?;
        tenant.set(
            keys::MAINTENANCE,
            json!({
                "since": now().to_string(),
                "secret": options.secret,
                "message": options.message,
                "retry": options.retry,
            }),
        );
        let tenant = self.update(&tenant).await?;
        event::dispatch(TenantMaintenanceModeEnabled {
            tenant: tenant.clone(),
        })
        .await?;
        Ok(tenant)
    }

    /// Bring a tenant out of maintenance mode.
    ///
    /// # Errors
    ///
    /// Fails when the tenant doesn't exist.
    pub async fn up(&self, id: &str) -> laravel::Result<Tenant> {
        let mut tenant = self.find_or_fail(id).await?;
        tenant.forget(keys::MAINTENANCE);
        let tenant = self.update(&tenant).await?;
        event::dispatch(TenantMaintenanceModeDisabled {
            tenant: tenant.clone(),
        })
        .await?;
        Ok(tenant)
    }
}
