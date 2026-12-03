//! Route groups for the central application and for tenants.
//!
//! ```no_run
//! use laravel::prelude::*;
//!
//! pub fn routes(route: &mut Router) {
//!     // example.com: the landing page and sign-up.
//!     tenancy::routes::central(route, |route| {
//!         route.get("/", async || "Welcome to the app");
//!     });
//!
//!     // acme.example.com, acme.com, ...: the tenant's app.
//!     tenancy::routes::tenant(route, |route| {
//!         route.get("/", async || format!("Hello, {}", tenancy::current_id().unwrap_or_default()));
//!     });
//! }
//! ```
//!
//! The global identification middleware has already found the tenant by the time a route runs,
//! so tenant routes only need to refuse central requests, and central routes tenant requests.

use laravel::routing::Router;

use crate::config::TenancyConfig;
use crate::identification::{
    CentralDomainsOnly, IdentificationStrategy, InitializeTenancyByPath,
    PreventAccessFromCentralDomains,
};

/// The central domains and identification mode, read from the running application when there is
/// one, and from the environment otherwise.
fn settings() -> (Vec<String>, Option<IdentificationStrategy>, String) {
    if laravel::context::Context::current().is_some()
        && let Some(config) = laravel::config().get::<TenancyConfig>()
    {
        return (
            config.central_domains.clone(),
            config.identification().unwrap_or_default(),
            config.path_parameter.clone(),
        );
    }
    let domains = std::env::var("TENANCY_CENTRAL_DOMAINS").map_or_else(
        |_| vec!["localhost".to_owned(), "127.0.0.1".to_owned()],
        |value| {
            value
                .split(',')
                .map(|domain| domain.trim().to_owned())
                .collect()
        },
    );
    let mode = TenancyConfig {
        identification: std::env::var("TENANCY_IDENTIFICATION").unwrap_or_default(),
        ..TenancyConfig::default()
    }
    .identification()
    .unwrap_or_default();
    let parameter = std::env::var("TENANCY_PATH_PARAMETER").unwrap_or_else(|_| "tenant".to_owned());
    (domains, mode, parameter)
}

/// Routes of the central application, such as the landing page and sign-up.
///
/// They're registered on the first central domain (`TENANCY_CENTRAL_DOMAINS`), so a central page
/// and a tenant page may share a path such as `/`, and they answer `404` to tenant requests.
/// With path or request-data identification, where central and tenants share a host, the group
/// isn't bound to a domain.
pub fn central(route: &mut Router, routes: impl FnOnce(&mut Router)) {
    let (domains, mode, _) = settings();
    let domain = domains
        .iter()
        .map(|domain| domain.trim())
        .find(|domain| !domain.is_empty());
    match domain {
        Some(domain)
            if !matches!(
                mode,
                Some(IdentificationStrategy::Path | IdentificationStrategy::RequestData)
            ) && is_host(domain) =>
        {
            route
                .domain(domain)
                .middleware(CentralDomainsOnly)
                .group(routes);
        }
        _ => route.middleware(CentralDomainsOnly).group(routes),
    }
}

/// Routes of the central application on one specific central domain, such as `admin.example.com`.
pub fn central_on(route: &mut Router, domain: &str, routes: impl FnOnce(&mut Router)) {
    route
        .domain(domain)
        .middleware(CentralDomainsOnly)
        .group(routes);
}

/// Routes of the tenant application. Everything inside runs as the request's tenant.
///
/// With `TENANCY_IDENTIFICATION=path`, the group is prefixed with `/{tenant}` and identifies the
/// tenant from it, as [`tenant_path`] does.
pub fn tenant(route: &mut Router, routes: impl FnOnce(&mut Router)) {
    let (_, mode, parameter) = settings();
    if mode == Some(IdentificationStrategy::Path) {
        return tenant_path_named(route, &parameter, routes);
    }
    route
        .middleware(PreventAccessFromCentralDomains)
        .group(routes);
}

/// Routes of the tenant application under `/{tenant}/...`, identified by the path. Handlers that
/// take path parameters receive the tenant ID first.
pub fn tenant_path(route: &mut Router, routes: impl FnOnce(&mut Router)) {
    let (_, _, parameter) = settings();
    tenant_path_named(route, &parameter, routes);
}

fn tenant_path_named(route: &mut Router, parameter: &str, routes: impl FnOnce(&mut Router)) {
    route
        .prefix(&format!("/{{{parameter}}}"))
        .middleware((InitializeTenancyByPath, PreventAccessFromCentralDomains))
        .group(routes);
}

/// Routes that work both in the central application and in tenants, such as a health page or
/// shared marketing pages. Inside them, [`tenancy::current()`](crate::current) tells which one
/// is serving the request.
pub fn universal(route: &mut Router, routes: impl FnOnce(&mut Router)) {
    route.prefix("").group(routes);
}

fn is_host(domain: &str) -> bool {
    domain.split('.').all(|label| {
        !label.is_empty()
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}
