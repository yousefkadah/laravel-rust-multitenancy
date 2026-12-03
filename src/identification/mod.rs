//! Finding a request's tenant, and the middleware that runs the request as it.
//!
//! With the default `TENANCY_IDENTIFICATION=domain_or_subdomain` the provider registers
//! [`IdentifyTenant`] as global middleware, so you never attach identification yourself: the
//! session, authentication and every handler already run inside the tenant. The
//! `InitializeTenancyBy*` middleware are for `TENANCY_IDENTIFICATION=manual`, when only some
//! routes should be tenant-aware.
//!
//! | Mode | Reads | Central when |
//! | --- | --- | --- |
//! | `domain` | the host, matched against `domains` | the host is a central domain |
//! | `subdomain` | the first label of `<label>.<central domain>` | the host is a central domain |
//! | `domain_or_subdomain` | a subdomain of a central domain, else the full host | the host is a central domain |
//! | `path` | the `{tenant}` route parameter | the route has none |
//! | `request_data` | the `X-Tenant` header, then the `?tenant=` query parameter | neither is present |
//! | `origin` | the host of the `Origin` header | there's no `Origin`, or it's central |
//!
//! A request that names a tenant that doesn't exist gets a `404`
//! ([`TenancyError::TenantCouldNotBeIdentified`]).

use std::sync::Arc;

use laravel::http::{Middleware, Next, Request, Response};

use crate::error::TenancyError;
use crate::tenancy::Tenancy;
use crate::tenant::{Tenant, keys};

mod strategy;

pub use strategy::IdentificationStrategy;

/// The cookie that lets someone through a tenant's maintenance mode.
pub const BYPASS_COOKIE: &str = "tenancy_bypass";

/// Find the tenant a request belongs to.
///
/// Returns `Ok(None)` for a central request.
///
/// # Errors
///
/// Fails with [`TenancyError::TenantCouldNotBeIdentified`] when the request names a tenant that doesn't
/// exist, and when the central database can't be read.
pub async fn identify(
    tenancy: &Tenancy,
    mode: IdentificationStrategy,
    request: &Request,
) -> laravel::Result<Option<Tenant>> {
    let config = tenancy.config();
    let found = match mode {
        IdentificationStrategy::Domain => {
            let host = request.host();
            if config.is_central_domain(&host) {
                return Ok(None);
            }
            tenancy.find_by_domain(&host).await?.ok_or(
                TenancyError::TenantCouldNotBeIdentified {
                    by: IdentificationStrategy::Domain,
                    value: host,
                },
            )?
        }
        IdentificationStrategy::Subdomain => {
            let host = request.host();
            if config.is_central_domain(&host) {
                return Ok(None);
            }
            let Some(label) = config.subdomain_of_central(&host) else {
                return Err(TenancyError::TenantCouldNotBeIdentified {
                    by: IdentificationStrategy::Subdomain,
                    value: host,
                }
                .into());
            };
            tenancy.find_by_domain(&label).await?.ok_or(
                TenancyError::TenantCouldNotBeIdentified {
                    by: IdentificationStrategy::Subdomain,
                    value: host,
                },
            )?
        }
        IdentificationStrategy::DomainOrSubdomain => {
            let host = request.host();
            if config.is_central_domain(&host) {
                return Ok(None);
            }
            let found = match config.subdomain_of_central(&host) {
                Some(label) => match tenancy.find_by_domain(&label).await? {
                    Some(tenant) => Some(tenant),
                    None => tenancy.find_by_domain(&host).await?,
                },
                None => tenancy.find_by_domain(&host).await?,
            };
            found.ok_or(TenancyError::TenantCouldNotBeIdentified {
                by: IdentificationStrategy::Domain,
                value: host,
            })?
        }
        IdentificationStrategy::RequestData => {
            let Some(id) = request_data(request, &config.header, &config.query_parameter) else {
                return Ok(None);
            };
            tenancy
                .find_cached(&id)
                .await?
                .ok_or(TenancyError::TenantCouldNotBeIdentified {
                    by: IdentificationStrategy::RequestData,
                    value: id,
                })?
        }
        IdentificationStrategy::Origin => {
            let Some(host) = request
                .header("origin")
                .and_then(|origin| url::Url::parse(origin).ok())
                .and_then(|origin| origin.host_str().map(str::to_owned))
            else {
                return Ok(None);
            };
            if config.is_central_domain(&host) {
                return Ok(None);
            }
            tenancy.find_by_domain(&host).await?.ok_or(
                TenancyError::TenantCouldNotBeIdentified {
                    by: IdentificationStrategy::Origin,
                    value: host,
                },
            )?
        }
        IdentificationStrategy::Path => {
            let Some(id) = request.route(&config.path_parameter).map(str::to_owned) else {
                return Ok(None);
            };
            tenancy
                .find_cached(&id)
                .await?
                .ok_or(TenancyError::TenantCouldNotBeIdentified {
                    by: IdentificationStrategy::Path,
                    value: id,
                })?
        }
    };

    if found.is_pending() {
        return Err(TenancyError::TenantCouldNotBeIdentified {
            by: mode,
            value: found.id,
        }
        .into());
    }
    Ok(Some(found))
}

/// The tenant ID a request names in the header, or else the query parameter.
fn request_data(request: &Request, header: &str, parameter: &str) -> Option<String> {
    if let Some(id) = request
        .header(header)
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        return Some(id.to_owned());
    }
    query_value(request, parameter)
}

fn query_value(request: &Request, name: &str) -> Option<String> {
    let query = request.uri().query()?;
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
        .filter(|value| !value.is_empty())
}

fn cookie(request: &Request, name: &str) -> Option<String> {
    request.header("cookie")?.split(';').find_map(|pair| {
        let (key, value) = pair.trim().split_once('=')?;
        (key == name).then(|| value.to_owned())
    })
}

/// Run the rest of the request as `tenant`, after checking its maintenance mode.
async fn initialize(
    tenancy: &Tenancy,
    tenant: Tenant,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let mut bypass_cookie = None;
    if tenant.is_down() {
        let secret = tenant
            .data
            .get(keys::MAINTENANCE)
            .and_then(|maintenance| maintenance.get("secret"))
            .and_then(|secret| secret.as_str())
            .map(str::to_owned);
        let allowed = match &secret {
            Some(secret) if cookie(&request, BYPASS_COOKIE).as_deref() == Some(secret.as_str()) => {
                true
            }
            Some(secret) if query_value(&request, "bypass").as_deref() == Some(secret.as_str()) => {
                bypass_cookie = Some(format!(
                    "{BYPASS_COOKIE}={secret}; Path=/; HttpOnly; SameSite=Lax"
                ));
                true
            }
            _ => false,
        };
        if !allowed {
            return Err(TenancyError::UnderMaintenance(tenant.id).into());
        }
    }

    let response = tenancy
        .scoped(Arc::new(tenant), next.run(request), true, true)
        .await?;
    Ok(match bypass_cookie {
        Some(cookie) => response.with_header("set-cookie", cookie),
        None => response,
    })
}

/// Global middleware that identifies the tenant of every request with `TENANCY_IDENTIFICATION`,
/// and runs the request as it. The provider registers it; you don't.
#[derive(Debug, Clone, Copy)]
pub struct IdentifyTenant {
    mode: IdentificationStrategy,
}

impl IdentifyTenant {
    /// Identify requests with `mode`.
    #[must_use]
    pub const fn new(mode: IdentificationStrategy) -> Self {
        Self { mode }
    }
}

impl Middleware for IdentifyTenant {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let tenancy = crate::tenancy().await?;
        match identify(&tenancy, self.mode, &request).await? {
            Some(tenant) => initialize(&tenancy, tenant, request, next).await,
            None => Ok(next.run(request).await),
        }
    }
}

/// Route middleware that identifies the tenant with one mode, and requires one. Skipped when a
/// tenant is already active, such as one the global middleware identified.
async fn initialize_by(
    mode: IdentificationStrategy,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if crate::tenant::context::current().is_some() {
        return Ok(next.run(request).await);
    }
    let tenancy = crate::tenancy().await?;
    match identify(&tenancy, mode, &request).await? {
        Some(tenant) => initialize(&tenancy, tenant, request, next).await,
        None => Err(TenancyError::CentralDomainAccess.into()),
    }
}

macro_rules! initializers {
    ($( $(#[$meta:meta])* $name:ident => $mode:expr ),* $(,)?) => { $(
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, Default)]
        pub struct $name;

        impl Middleware for $name {
            async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
                initialize_by($mode, request, next).await
            }
        }
    )* };
}

initializers! {
    /// Identify the tenant by the request's full host, such as `acme.com`.
    InitializeTenancyByDomain => IdentificationStrategy::Domain,
    /// Identify the tenant by the subdomain of a central domain, such as `acme` in
    /// `acme.example.com`.
    InitializeTenancyBySubdomain => IdentificationStrategy::Subdomain,
    /// Identify the tenant by a subdomain of a central domain, or else by the full host.
    InitializeTenancyByDomainOrSubdomain => IdentificationStrategy::DomainOrSubdomain,
    /// Identify the tenant by the `{tenant}` route parameter. [`routes::tenant_path`](crate::routes::tenant_path)
    /// attaches it for you.
    InitializeTenancyByPath => IdentificationStrategy::Path,
    /// Identify the tenant by the `X-Tenant` header or the `?tenant=` query parameter.
    InitializeTenancyByRequestData => IdentificationStrategy::RequestData,
    /// Identify the tenant by the host of the `Origin` header, for SPAs calling an API.
    InitializeTenancyByOriginHeader => IdentificationStrategy::Origin,
}

/// Route middleware that answers `404` unless a tenant is active. [`routes::tenant`](crate::routes::tenant)
/// attaches it, so tenant routes never run in the central application.
#[derive(Debug, Clone, Copy, Default)]
pub struct PreventAccessFromCentralDomains;

impl Middleware for PreventAccessFromCentralDomains {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if crate::tenant::context::current().is_none() {
            return Err(TenancyError::CentralDomainAccess.into());
        }
        Ok(next.run(request).await)
    }
}

/// Another name for [`PreventAccessFromCentralDomains`].
pub type RequireTenant = PreventAccessFromCentralDomains;

/// Route middleware that answers `404` unless the request is on a central domain and no tenant is
/// active. [`routes::central`](crate::routes::central) attaches it.
#[derive(Debug, Clone, Copy, Default)]
pub struct CentralDomainsOnly;

impl Middleware for CentralDomainsOnly {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if let Some(tenant) = crate::tenant::context::current() {
            return Err(TenancyError::TenantDomainAccess(tenant.id.clone()).into());
        }
        let tenancy = crate::tenancy().await?;
        if !tenancy.config().is_central_domain(&request.host()) {
            return Err(TenancyError::TenantDomainAccess(request.host()).into());
        }
        Ok(next.run(request).await)
    }
}

/// Middleware that answers `404` when the request is on a host that is neither a central domain
/// nor the domain of the active tenant.
#[derive(Debug, Clone, Copy, Default)]
pub struct PreventAccessFromUnwantedDomains;

impl Middleware for PreventAccessFromUnwantedDomains {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let tenancy = crate::tenancy().await?;
        let host = request.host();
        if crate::tenant::context::current().is_none() && !tenancy.config().is_central_domain(&host)
        {
            return Err(TenancyError::TenantCouldNotBeIdentified {
                by: IdentificationStrategy::Domain,
                value: host,
            }
            .into());
        }
        Ok(next.run(request).await)
    }
}

/// The session key that records which tenant a session belongs to.
pub const SESSION_KEY: &str = "tenancy.tenant_id";

/// `web` middleware that keeps sessions per tenant: a session started in one tenant is emptied
/// before another tenant (or the central app) can read it. The provider appends it to the `web`
/// group.
///
/// Without it, path identification and a session cookie shared across subdomains would let a
/// user logged in to one tenant appear logged in to another.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScopeSessions;

impl Middleware for ScopeSessions {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if let Ok(session) = request.session() {
            let owner = crate::tenant::context::current_id();
            let recorded: Option<String> = session.get(SESSION_KEY);
            match (&recorded, &owner) {
                (None, None) => {}
                (Some(recorded), Some(owner)) if recorded == owner => {}
                (None, Some(owner)) if session.all().is_empty() || only_framework_keys(session) => {
                    session.put(SESSION_KEY, owner);
                }
                _ => {
                    session.invalidate()?;
                    if let Some(owner) = &owner {
                        session.put(SESSION_KEY, owner);
                    }
                }
            }
        }
        Ok(next.run(request).await)
    }
}

/// Whether a session holds only what Laravel puts in every session, such as the CSRF token.
fn only_framework_keys(session: &laravel::session::Session) -> bool {
    session
        .all()
        .keys()
        .all(|key| key.starts_with('_') || key == SESSION_KEY)
}
