//! The `log` bootstrapper: the tenant's code runs inside a `tracing` span named `tenant` with
//! the tenant's ID, so every event — the application's, the framework's and its libraries' —
//! carries the tenant.
//!
//! Independently of it, Laravel log lines written while a tenant is active always carry a
//! `tenant` context value.

use futures_util::future::BoxFuture;

use super::{Bootstrapper, BootstrapperKind, TenantScope};

/// See the [module documentation](self).
#[derive(Debug, Clone, Copy, Default)]
pub struct LogBootstrapper;

impl Bootstrapper for LogBootstrapper {
    fn name(&self) -> &'static str {
        BootstrapperKind::Log.as_str()
    }

    fn bootstrap<'a>(&'a self, scope: &'a mut TenantScope) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let span = tracing::info_span!("tenant", tenant = %scope.tenant().id);
            scope.instrument(span);
            Ok(())
        })
    }
}
