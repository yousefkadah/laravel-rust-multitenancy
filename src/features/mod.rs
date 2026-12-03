//! Optional features, one file each.
//!
//! | Feature | File | What |
//! | --- | --- | --- |
//! | Tenant assets | [`assets`] | Public files per tenant, served at `/tenancy/assets/...` ([`TenantAssets`], on by default) |
//! | Impersonation | [`impersonation`] | One-time tokens to log in to a tenant as one of its users |
//! | Maintenance mode | [`maintenance`] | `503` per tenant, with a bypass secret |
//! | Pending pool | [`pending`] | Tenants created ahead of time for instant sign-ups |
//! | Tenant config | [`tenant_config`] | Settings that differ per tenant |
//! | Universal routes | [`universal_routes`] | Routes that serve both the central app and tenants |
//! | Cross-domain redirect | [`redirect`] | URLs and redirects on another tenant's domain |
//!
//! Features that need to register something at startup implement [`Feature`]; add your own with
//! [`TenancyServiceProvider::feature`](crate::TenancyServiceProvider::feature).

pub mod assets;
pub mod impersonation;
pub mod maintenance;
pub mod pending;
pub mod redirect;
pub mod tenant_config;
pub mod universal_routes;

use laravel::container::Registrar;

pub use assets::{ASSET_PREFIX, TenantAssets, global_asset, serve_tenant_asset, tenant_asset};
pub use impersonation::{Impersonation, consume_impersonation, impersonate};
pub use maintenance::DownOptions;
pub use redirect::{redirect_to, url_on};
pub use tenant_config::setting;

use crate::config::TenancyConfig;

/// An optional feature that registers routes, middleware or drivers at startup.
///
/// ```no_run
/// use laravel::container::Registrar;
/// use tenancy::TenancyConfig;
/// use tenancy::features::Feature;
///
/// /// A per-tenant `robots.txt`.
/// struct Robots;
///
/// impl Feature for Robots {
///     fn name(&self) -> &'static str {
///         "robots"
///     }
///
///     fn register(&self, app: &mut Registrar, _config: &TenancyConfig) {
///         app.routing().web(|route| {
///             route.get("/robots.txt", async || {
///                 tenancy::features::setting("robots", "User-agent: *".to_owned())
///             });
///         });
///     }
/// }
///
/// tenancy::TenancyServiceProvider::new().feature(Robots);
/// ```
pub trait Feature: Send + Sync + 'static {
    /// A short name for logs.
    fn name(&self) -> &'static str;

    /// Register what the feature needs.
    fn register(&self, app: &mut Registrar, config: &TenancyConfig);
}
