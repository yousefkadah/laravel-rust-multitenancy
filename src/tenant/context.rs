//! Which tenant the running code belongs to.
//!
//! The tenant is tracked in three layers, read in this order:
//!
//! 1. A task-local scope set by [`Tenancy::run`](crate::Tenancy::run) and by the identification
//!    middleware. It covers exactly the future that runs as the tenant, and
//!    [`Tenancy::central`](crate::Tenancy::central) sets it to "no tenant".
//! 2. A hidden value on the Laravel [context](laravel::context). Laravel copies context values into
//!    every queued job, queued listener and workflow dispatched from the request, so they know their
//!    tenant without any code in the job.
//! 3. The tenant of the whole process, which `tenants:run` sets in the child process it starts.

use std::future::Future;
use std::sync::{Arc, OnceLock};

use laravel::context::{self, Context};
use serde_json::Value;

use crate::tenant::{Tenant, keys};

/// The hidden context key that carries the active tenant into jobs and workflows.
pub const CONTEXT_KEY: &str = "tenancy.tenant";

/// The logged context key: every log line written while a tenant is active carries it.
pub const LOG_KEY: &str = "tenant";

tokio::task_local! {
    static CURRENT: Option<Arc<Tenant>>;
}

static PROCESS_TENANT: OnceLock<Arc<Tenant>> = OnceLock::new();

/// The tenant the running code belongs to, or `None` in the central application.
///
/// ```no_run
/// # fn example() {
/// if let Some(tenant) = tenancy::current() {
///     tracing::info!(tenant = %tenant.id, "Serving a tenant");
/// }
/// # }
/// ```
#[must_use]
pub fn current() -> Option<Arc<Tenant>> {
    if let Ok(scoped) = CURRENT.try_with(Clone::clone) {
        return scoped;
    }
    if let Some(tenant) = from_context() {
        return Some(Arc::new(tenant));
    }
    PROCESS_TENANT.get().cloned()
}

/// The ID of the tenant the running code belongs to.
#[must_use]
pub fn current_id() -> Option<String> {
    current().map(|tenant| tenant.id.clone())
}

/// Whether the running code belongs to a tenant.
#[must_use]
pub fn initialized() -> bool {
    current().is_some()
}

/// Whether a tenant scope (or an explicit central scope) surrounds the running code, as opposed
/// to a tenant that's only known from the context values a job carries.
#[must_use]
pub fn in_scope() -> bool {
    CURRENT.try_with(|_| ()).is_ok()
}

fn from_context() -> Option<Tenant> {
    Context::current()?;
    let value: Value = context::get_hidden(CONTEXT_KEY)?;
    serde_json::from_value(value).ok()
}

/// Run `future` with `tenant` (or no tenant) as the task-local tenant.
pub(crate) fn scope<F: Future>(
    tenant: Option<Arc<Tenant>>,
    future: F,
) -> impl Future<Output = F::Output> {
    CURRENT.scope(tenant, future)
}

/// The tenant as it travels in context values: everything but its database password, which
/// would otherwise land in every queued job's payload.
pub(crate) fn snapshot(tenant: &Tenant) -> Value {
    let mut tenant = tenant.clone();
    tenant.data.remove(keys::DB_PASSWORD);
    serde_json::to_value(tenant).unwrap_or(Value::Null)
}

/// Put `tenant` (or nothing) on the Laravel context and return what was there before, so the
/// caller can restore it. `propagate` decides whether queued work dispatched meanwhile carries the
/// tenant (the `queue` bootstrapper).
pub(crate) fn set_context_values(
    tenant: Option<&Tenant>,
    propagate: bool,
) -> Option<(Option<Value>, Option<Value>)> {
    Context::current()?;
    let previous = (
        context::get_hidden::<Value>(CONTEXT_KEY),
        context::get::<Value>(LOG_KEY),
    );
    match tenant {
        Some(tenant) => {
            if propagate {
                context::add_hidden(CONTEXT_KEY, snapshot(tenant));
            } else {
                context::forget_hidden(CONTEXT_KEY);
            }
            context::add(LOG_KEY, &tenant.id);
        }
        None => {
            context::forget_hidden(CONTEXT_KEY);
            context::forget(LOG_KEY);
        }
    }
    Some(previous)
}

/// Restore what [`set_context_values`] replaced.
pub(crate) fn restore_context_values(previous: Option<(Option<Value>, Option<Value>)>) {
    let Some((hidden, logged)) = previous else {
        return;
    };
    if Context::current().is_none() {
        return;
    }
    match hidden {
        Some(value) => context::add_hidden(CONTEXT_KEY, value),
        None => context::forget_hidden(CONTEXT_KEY),
    }
    match logged {
        Some(value) => context::add(LOG_KEY, value),
        None => context::forget(LOG_KEY),
    }
}

/// Make `tenant` the tenant of the whole process. `tenants:run` does this in the child process it
/// starts, so every command it runs is tenant-scoped. Only the first call wins.
pub(crate) fn set_process_tenant(tenant: Tenant) {
    let _ = PROCESS_TENANT.set(Arc::new(tenant));
}

/// The process-wide tenant set by `tenants:run`, if any.
#[must_use]
pub fn process_tenant() -> Option<Arc<Tenant>> {
    PROCESS_TENANT.get().cloned()
}
