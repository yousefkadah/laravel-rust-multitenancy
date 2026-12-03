//! Optional features: tenant assets, impersonation, per-tenant settings and cross-domain URLs.

use std::time::Duration;

use laravel::container::Registrar;
use laravel::db;
use laravel::http::Request;
use serde::{Deserialize, Serialize};

use crate::config::TenancyConfig;
use crate::error::TenancyError;
use crate::tenant::Tenant;

pub mod maintenance;

/// The path prefix of the tenant asset route.
pub const ASSET_PREFIX: &str = "/tenancy/assets";

pub(crate) fn register(app: &mut Registrar, _config: &TenancyConfig) {
    app.routing().web(|route| {
        route.get(&format!("{ASSET_PREFIX}/{{*path}}"), serve_tenant_asset);
    });
}

/// `GET /tenancy/assets/{*path}`: a file from the active tenant's `public` disk directory.
/// Answers `404` in the central application and for missing files.
///
/// # Errors
///
/// Fails with a `404` when no tenant is active or the file doesn't exist.
pub async fn serve_tenant_asset(
    request: Request,
) -> laravel::Result<laravel::storage::FileResponse> {
    if crate::tenant::context::current().is_none() {
        return Err(TenancyError::NotInitialized.into());
    }
    let path = request.route("path").unwrap_or_default().to_owned();
    let disk = crate::storage::disk("public")?;
    if !disk.exists(&path).await? {
        return Err(laravel::abort(404));
    }
    disk.response(&path)
}

/// The URL path of a file on the active tenant's `public` disk, served by the tenant asset
/// route. Use it like `asset(..)` in tenant pages.
#[must_use]
pub fn tenant_asset(path: &str) -> String {
    format!("{ASSET_PREFIX}/{}", path.trim_start_matches('/'))
}

/// The URL path of a file in the application's `public` directory, shared by every tenant.
#[must_use]
pub fn global_asset(path: &str) -> String {
    format!("/{}", path.trim_start_matches('/'))
}

/// A tenant setting from the active tenant's `data`, or `default` in the central application and
/// when the tenant doesn't set it. Use it for values that differ per tenant, such as a mail
/// sender name.
#[must_use]
pub fn setting<T: serde::de::DeserializeOwned>(key: &str, default: T) -> T {
    crate::tenant::context::current()
        .and_then(|tenant| tenant.get::<T>(key))
        .unwrap_or(default)
}

/// A URL on another domain with the scheme and port of the current request, for redirecting from
/// the central sign-up page to the new tenant's domain.
///
/// ```no_run
/// # fn example(request: &laravel::http::Request) {
/// let url = tenancy::features::url_on(request, "acme.example.com", "/dashboard");
/// // http://acme.example.com:8000/dashboard in development
/// # }
/// ```
#[must_use]
pub fn url_on(request: &Request, domain: &str, path: &str) -> String {
    let origin = request.origin();
    let scheme = origin
        .split_once("://")
        .map_or("http", |(scheme, _)| scheme);
    let port = origin
        .rsplit_once(':')
        .filter(|(_, port)| port.bytes().all(|byte| byte.is_ascii_digit()))
        .map_or_else(String::new, |(_, port)| format!(":{port}"));
    format!("{scheme}://{domain}{port}/{}", path.trim_start_matches('/'))
}

/// A one-time token that lets a central administrator log in to a tenant as one of its users.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Impersonation {
    /// The token, 64 hexadecimal characters.
    pub token: String,
    /// The tenant the token is for.
    pub tenant_id: String,
    /// The user to log in as, in the tenant's database.
    pub user_id: String,
    /// The auth guard to log in with, if not the default.
    pub auth_guard: Option<String>,
    /// Where to send the user after logging in.
    pub redirect_url: String,
}

/// Create an impersonation token in the central database. Send the administrator to
/// `/tenancy/impersonate/<token>` on one of the tenant's domains, where your handler calls
/// [`consume_impersonation`] and logs the user in.
///
/// # Errors
///
/// Fails when the central database can't be written.
pub async fn impersonate(
    tenant: &Tenant,
    user_id: impl ToString,
    redirect_url: &str,
    auth_guard: Option<&str>,
) -> laravel::Result<Impersonation> {
    let tenancy = crate::tenancy().await?;
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple(),
    );
    let user_id = user_id.to_string();
    let tenant_id = &tenant.id;
    let now = laravel::now().timestamp();
    let central = db::connection(tenancy.central_connection())?;
    db::query!(
        central,
        "INSERT INTO tenant_user_impersonation_tokens (token, tenant_id, user_id, auth_guard, redirect_url, created_at) \
         VALUES ({token}, {tenant_id}, {user_id}, {auth_guard}, {redirect_url}, {now})"
    )
    .insert()
    .await?;
    Ok(Impersonation {
        token,
        tenant_id: tenant.id.clone(),
        user_id,
        auth_guard: auth_guard.map(str::to_owned),
        redirect_url: redirect_url.to_owned(),
    })
}

/// Use up an impersonation token inside the tenant it was made for. Returns who to log in as.
/// The token is deleted, so it works once.
///
/// # Errors
///
/// Fails with [`TenancyError::InvalidImpersonationToken`] (a `403`) when the token doesn't exist,
/// is for another tenant, or is older than `TENANCY_IMPERSONATION_TTL` seconds.
pub async fn consume_impersonation(token: &str) -> laravel::Result<Impersonation> {
    let tenancy = crate::tenancy().await?;
    let current = crate::tenant::context::current_id().ok_or(TenancyError::NotInitialized)?;
    let central = db::connection(tenancy.central_connection())?;
    let row = db::query!(
        central,
        "SELECT token, tenant_id, user_id, auth_guard, redirect_url, created_at \
         FROM tenant_user_impersonation_tokens WHERE token = {token}"
    )
    .use_write_connection()
    .select_one()
    .await?
    .ok_or(TenancyError::InvalidImpersonationToken)?;
    db::query!(
        central,
        "DELETE FROM tenant_user_impersonation_tokens WHERE token = {token}"
    )
    .delete()
    .await?;

    let created_at: Option<laravel::time::Timestamp> = row.try_get("created_at")?;
    let ttl = Duration::from_secs(tenancy.config().impersonation_ttl);
    let fresh = created_at.is_some_and(|created| {
        let age = laravel::now().timestamp().as_second() - created.as_second();
        u64::try_from(age).is_ok_and(|age| age <= ttl.as_secs())
    });
    let impersonation = Impersonation {
        token: row.try_get("token")?,
        tenant_id: row.try_get("tenant_id")?,
        user_id: row.try_get("user_id")?,
        auth_guard: row.try_get("auth_guard")?,
        redirect_url: row.try_get("redirect_url")?,
    };
    if !fresh || impersonation.tenant_id != current {
        return Err(TenancyError::InvalidImpersonationToken.into());
    }
    Ok(impersonation)
}
