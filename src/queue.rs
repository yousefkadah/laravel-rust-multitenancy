//! The `queue` bootstrapper: queued work runs as the tenant that dispatched it.
//!
//! While a tenant is active, the package keeps it on the Laravel context, and Laravel copies the
//! context into every job, queued listener, queued notification and workflow dispatched there. On
//! the worker, [`tenancy::current()`](crate::current), the tenant cache prefix and
//! [`tenancy::storage`](crate::storage) already know the tenant, with no code in the job.
//!
//! A job starts with the application's default database connection, though, because Laravel Rust
//! runs each job in a fresh scope. Add [`tenant_aware`] to the job's middleware and its whole
//! `handle` runs inside [`Tenancy::run`](crate::Tenancy::run), on the tenant's database:
//!
//! ```no_run
//! use laravel::queue::{IntoMiddleware, Queueable, job};
//!
//! #[derive(Queueable)]
//! pub struct SendInvoice {
//!     pub invoice_id: i64,
//! }
//!
//! #[job]
//! impl SendInvoice {
//!     fn middleware(&self) -> impl IntoMiddleware {
//!         tenancy::queue::tenant_aware
//!     }
//!
//!     async fn handle(self) -> laravel::Result<()> {
//!         // Queries here use the tenant's database...
//!         Ok(())
//!     }
//! }
//! ```
//!
//! Laravel restores a job's models before its middleware runs, so tenant-aware jobs should carry
//! IDs rather than tenant models, and load the models in `handle`.

use laravel::queue::{Next, Queueable, job, middleware};

/// Job middleware that runs the job as the tenant that dispatched it. Jobs dispatched in the
/// central application run unchanged.
///
/// # Errors
///
/// Fails when the tenant no longer exists, or when the job fails.
#[middleware]
pub async fn tenant_aware(next: Next) -> laravel::Result<()> {
    let Some(snapshot) = crate::tenant::context::current() else {
        return next.run().await;
    };
    // The `sync` connection runs jobs inside the dispatching task, where the tenant may still be
    // in scope but the database default has been reset: check the connection, not the scope.
    let connection = crate::database::connection_name(&snapshot.id);
    if laravel::db::manager().default_connection_name() == connection {
        return next.run().await;
    }
    let tenancy = crate::tenancy().await?;
    let tenant = tenancy.find_or_fail(&snapshot.id).await?;
    tenancy.run(&tenant, next.run()).await?
}

/// The create pipeline as a job, dispatched by [`Tenancy::create`](crate::Tenancy::create) when
/// `TENANCY_QUEUE_LIFECYCLE=true`: create the database, migrate it and seed it.
#[derive(Queueable)]
pub struct SetUpTenant {
    /// The tenant to set up.
    pub tenant_id: String,
}

#[job(tries = 1)]
impl SetUpTenant {
    async fn handle(self) -> laravel::Result<()> {
        let tenancy = crate::tenancy().await?;
        let tenant = tenancy.find_or_fail(&self.tenant_id).await?;
        tenancy.set_up(&tenant).await
    }
}

pub(crate) async fn dispatch_set_up(tenant: &crate::Tenant) -> laravel::Result<()> {
    SetUpTenant {
        tenant_id: tenant.id.clone(),
    }
    .dispatch()
    .await?;
    Ok(())
}
