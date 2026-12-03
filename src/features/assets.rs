//! Tenant assets: public files per tenant, served by a route of the package.
//!
//! Files on the `public` disk written through [`tenancy::storage`](crate::storage) land in the
//! tenant's own directory. [`tenant_asset`] builds the URL that serves them back, inside the
//! tenant only; [`global_asset`] points at the shared `public/` directory.

use laravel::container::Registrar;
use laravel::http::Request;

use super::Feature;
use crate::config::TenancyConfig;
use crate::error::TenancyError;

/// The path prefix of the tenant asset route.
pub const ASSET_PREFIX: &str = "/tenancy/assets";

/// Serves the files of the active tenant's `public` disk directory at
/// `/tenancy/assets/{*path}`. On by default.
#[derive(Debug, Clone, Copy, Default)]
pub struct TenantAssets;

impl Feature for TenantAssets {
    fn name(&self) -> &'static str {
        "assets"
    }

    fn register(&self, app: &mut Registrar, _config: &TenancyConfig) {
        app.routing().web(|route| {
            route.get(&format!("{ASSET_PREFIX}/{{*path}}"), serve_tenant_asset);
        });
    }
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
