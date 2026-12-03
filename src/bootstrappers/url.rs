//! The `url` bootstrapper: absolute URLs on the active tenant's domain.
//!
//! `APP_URL` is one URL for the whole application. With `url` in `TENANCY_BOOTSTRAPPERS`,
//! [`to`] builds URLs on the tenant's first domain instead — for links in mails and notifications
//! sent from tenant code, including queued ones:
//!
//! ```no_run
//! # async fn example() -> laravel::Result<()> {
//! // In tenant `acme` with the domain `acme.example.com` and APP_URL=https://example.com:
//! let url = tenancy::bootstrappers::url::to("/invoices/42").await?;
//! assert_eq!(url, "https://acme.example.com/invoices/42");
//! # Ok(()) }
//! ```
//!
//! A subdomain label `acme` becomes `acme.<first central domain>`. The scheme and port come from
//! `APP_URL`.

use super::{Bootstrapper, BootstrapperKind};
use crate::config::TenancyConfig;

/// See the [module documentation](self).
#[derive(Debug, Clone, Copy, Default)]
pub struct UrlBootstrapper;

impl Bootstrapper for UrlBootstrapper {
    fn name(&self) -> &'static str {
        BootstrapperKind::Url.as_str()
    }
}

/// The root URL of the active tenant, such as `https://acme.example.com`, or `APP_URL` in the
/// central application, while the `url` bootstrapper is off, and for a tenant without domains.
///
/// # Errors
///
/// Fails when the tenant's domains can't be read.
pub async fn root() -> laravel::Result<String> {
    let app = laravel::config();
    let base = app.app.url.trim_end_matches('/').to_owned();
    let Some(tenant) = crate::tenant::context::current() else {
        return Ok(base);
    };
    let Some(config) = app.get::<TenancyConfig>() else {
        return Ok(base);
    };
    if !config.bootstraps(BootstrapperKind::Url) {
        return Ok(base);
    }
    let tenancy = crate::tenancy().await?;
    let Some(domain) = tenancy.domains(&tenant.id).await?.into_iter().next() else {
        return Ok(base);
    };
    let host = if domain.is_subdomain() {
        let central = config
            .central_domains
            .iter()
            .map(|central| central.trim())
            .find(|central| !central.is_empty())
            .unwrap_or("localhost");
        format!("{}.{central}", domain.domain)
    } else {
        domain.domain
    };
    Ok(with_host(&base, &host))
}

/// `path` as an absolute URL under [`root`].
///
/// # Errors
///
/// Fails when the tenant's domains can't be read.
pub async fn to(path: &str) -> laravel::Result<String> {
    Ok(format!(
        "{}/{}",
        root().await?,
        path.trim_start_matches('/')
    ))
}

/// `base` with its host replaced, keeping the scheme and port.
fn with_host(base: &str, host: &str) -> String {
    let Ok(mut url) = url::Url::parse(base) else {
        return format!("http://{host}");
    };
    if url.set_host(Some(host)).is_err() {
        return format!("http://{host}");
    }
    url.as_str().trim_end_matches('/').to_owned()
}

#[cfg(test)]
mod tests {
    use super::with_host;

    #[test]
    fn hosts_are_swapped_keeping_scheme_and_port() {
        assert_eq!(
            with_host("https://example.com", "acme.example.com"),
            "https://acme.example.com"
        );
        assert_eq!(
            with_host("http://localhost:8000", "acme.localhost"),
            "http://acme.localhost:8000"
        );
        assert_eq!(with_host("not a url", "acme.com"), "http://acme.com");
    }
}
