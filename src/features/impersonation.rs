//! User impersonation: a central administrator logs in to a tenant as one of its users with a
//! one-time token kept in the central `tenant_user_impersonation_tokens` table.

use std::time::Duration;

use laravel::db;
use serde::{Deserialize, Serialize};

use crate::error::TenancyError;
use crate::tenant::Tenant;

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
    // Claim the token by deleting it: only the request whose delete removed the row may log in,
    // so two requests racing with one token can't both use it.
    let claimed = db::query!(
        central,
        "DELETE FROM tenant_user_impersonation_tokens WHERE token = {token}"
    )
    .delete()
    .await?;
    if claimed == 0 {
        return Err(TenancyError::InvalidImpersonationToken.into());
    }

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
