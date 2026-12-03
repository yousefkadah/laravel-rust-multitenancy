//! Maintenance mode per tenant: [`Tenancy::down`](crate::Tenancy::down) and
//! [`Tenancy::up`](crate::Tenancy::up), the `tenants:down` / `tenants:up` commands, and the
//! check identification runs before a tenant's request.

use laravel::http::Request;

use crate::error::TenancyError;
use crate::identification::request::{cookie, query_value};
use crate::tenant::{Tenant, keys};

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
