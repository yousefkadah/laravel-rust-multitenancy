//! Sessions and tenants.
//!
//! [`ScopeSessions`] is always on: the provider appends it to the `web` group so a session
//! started in one tenant is emptied before another tenant (or the central app) can read it.
//!
//! The `session` bootstrapper (off by default) additionally stores *database* sessions in the
//! tenant's own database instead of the central one: the [`database`](super::database)
//! bootstrapper then leaves the session connection alone, and the session starts on the
//! tenant's connection. That needs a domain, subdomain, request-data or origin
//! identification, which run before the session starts; every tenant database needs a
//! `sessions` table.

use laravel::http::{Middleware, Next, Request, Response};

use super::{Bootstrapper, BootstrapperKind};

/// The session key that records which tenant a session belongs to.
pub const SESSION_KEY: &str = "tenancy.tenant_id";

/// See the [module documentation](self).
#[derive(Debug, Clone, Copy, Default)]
pub struct SessionBootstrapper;

impl Bootstrapper for SessionBootstrapper {
    fn name(&self) -> &'static str {
        BootstrapperKind::Session.as_str()
    }
}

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
