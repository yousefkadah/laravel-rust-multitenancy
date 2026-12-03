//! Cross-domain redirects: links from the central app to a tenant's domain, such as after
//! sign-up.

use laravel::http::{Redirect, Request};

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

/// A redirect to `path` on another domain, keeping the request's scheme and port. See [`url_on`].
pub fn redirect_to(request: &Request, domain: &str, path: &str) -> Redirect {
    Redirect::to(url_on(request, domain, path))
}
