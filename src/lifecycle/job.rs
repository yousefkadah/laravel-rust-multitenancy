use futures_util::future::BoxFuture;

use crate::config::TenancyConfig;
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// One step of a lifecycle [`Pipeline`](super::Pipeline), such as creating the tenant's
/// database.
///
/// Add your own to the create or delete pipeline with
/// [`TenancyServiceProvider::on_create`](crate::TenancyServiceProvider::on_create) and
/// [`on_delete`](crate::TenancyServiceProvider::on_delete):
///
/// ```no_run
/// use futures_util::future::BoxFuture;
/// use tenancy::lifecycle::LifecycleJob;
/// use tenancy::{Tenancy, Tenant};
///
/// struct CreateStripeCustomer;
///
/// impl LifecycleJob for CreateStripeCustomer {
///     fn name(&self) -> &'static str {
///         "create_stripe_customer"
///     }
///
///     fn run<'a>(&'a self, tenancy: &'a Tenancy, tenant: &'a Tenant) -> BoxFuture<'a, laravel::Result<()>> {
///         Box::pin(async move {
///             let mut tenant = tenant.clone();
///             tenant.set("stripe_customer", "cus_123");
///             tenancy.update(&tenant).await.map(|_| ())
///         })
///     }
/// }
/// ```
pub trait LifecycleJob: Send + Sync + 'static {
    /// A short name for logs and errors, such as `create_database`.
    fn name(&self) -> &'static str;

    /// Whether the job runs for `tenant` with these settings. Always, by default.
    fn should_run(&self, tenant: &Tenant, config: &TenancyConfig) -> bool {
        let _ = (tenant, config);
        true
    }

    /// Do the job.
    ///
    /// # Errors
    ///
    /// An error stops the pipeline. A failed create pipeline removes the tenant again.
    fn run<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        tenant: &'a Tenant,
    ) -> BoxFuture<'a, laravel::Result<()>>;
}
