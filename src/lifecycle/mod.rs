//! The tenant lifecycle: what happens when a tenant is created and deleted.
//!
//! Two [`Pipeline`]s of [`LifecycleJob`]s, one file per step:
//!
//! | Pipeline | Steps ([`LifecycleStep`]) | Switched by |
//! | --- | --- | --- |
//! | create | [`CreateDatabase`] → [`MigrateDatabase`] → [`SeedDatabase`] | `TENANCY_CREATE_DATABASE`, `TENANCY_MIGRATE_DATABASE`, `TENANCY_SEED_DATABASE` |
//! | delete | [`DeleteDatabase`] → [`DeleteDomains`] | `TENANCY_DELETE_DATABASE` |
//!
//! The create pipeline runs inline or in the queued [`SetUpTenant`] job, by
//! [`ExecutionMode`] (`TENANCY_QUEUE_LIFECYCLE`). Apps add jobs with
//! [`TenancyServiceProvider::on_create`](crate::TenancyServiceProvider::on_create) and
//! [`on_delete`](crate::TenancyServiceProvider::on_delete).

mod create_database;
mod delete_database;
mod delete_domains;
mod execution_mode;
mod job;
pub(crate) mod migrate_database;
mod pipeline;
pub(crate) mod seed_database;
pub(crate) mod set_up_tenant;
mod step;

pub use create_database::CreateDatabase;
pub use delete_database::DeleteDatabase;
pub use delete_domains::DeleteDomains;
pub use execution_mode::ExecutionMode;
pub use job::LifecycleJob;
pub use migrate_database::MigrateDatabase;
pub use pipeline::Pipeline;
pub use seed_database::SeedDatabase;
pub use set_up_tenant::SetUpTenant;
pub use step::LifecycleStep;
