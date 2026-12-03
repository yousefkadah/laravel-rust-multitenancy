//! The `database` bootstrapper: the tenant's connection is the default connection of the
//! tenant's code, so models, the query builder and `db::query!` use the tenant's database with
//! no change to the application.
//!
//! At startup it also keeps the framework's own tables (queued jobs, failed jobs, batches,
//! database sessions and cache, workflows) on the central connection: otherwise a job
//! dispatched inside a tenant would land in the tenant's `jobs` table, where no worker looks.
//! With the [`session`](super::session) bootstrapper on, database sessions follow the tenant
//! instead.

use futures_util::future::BoxFuture;
use laravel::config::Config;

use super::{Bootstrapper, BootstrapperKind, TenantScope};
use crate::config::TenancyConfig;

/// See the [module documentation](self).
#[derive(Debug, Clone, Copy, Default)]
pub struct DatabaseBootstrapper;

impl Bootstrapper for DatabaseBootstrapper {
    fn name(&self) -> &'static str {
        BootstrapperKind::Database.as_str()
    }

    fn configure(&self, config: &mut Config, tenancy: &TenancyConfig) {
        let central = tenancy.central_connection_name(config);
        pin_infrastructure(
            config,
            &central,
            !tenancy.bootstraps(BootstrapperKind::Session),
        );
    }

    fn bootstrap<'a>(&'a self, scope: &'a mut TenantScope) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let tenancy = scope.tenancy().clone();
            let database = tenancy.database(scope.tenant())?;
            let lease = tenancy
                .connections()
                .lease(&database, tenancy.config().db_max_tenant_connections);
            scope.keep(lease);
            scope.use_connection(database.connection);
            Ok(())
        })
    }
}

/// Point every framework table that has no connection of its own at the central connection.
fn pin_infrastructure(config: &mut Config, central: &str, sessions: bool) {
    use laravel::config::cache::StoreConfig as CacheStore;
    use laravel::config::queue::{ConnectionConfig as QueueConnection, FailedJobs};
    use laravel::config::session::Driver as SessionDriver;
    use laravel::config::workflow::StoreConfig as WorkflowStore;

    let pin = |connection: &mut Option<String>| {
        if connection.is_none() {
            *connection = Some(central.to_owned());
        }
    };
    for connection in config.queue.connections.values_mut() {
        if let QueueConnection::Database(queue) = connection {
            pin(&mut queue.connection);
        }
    }
    if let FailedJobs::Database(failed) = &mut config.queue.failed {
        pin(&mut failed.connection);
    }
    pin(&mut config.queue.batches.connection);
    if sessions && config.session.driver == SessionDriver::Database {
        pin(&mut config.session.connection);
    }
    for store in config.cache.stores.values_mut() {
        if let CacheStore::Database(store) = store {
            pin(&mut store.connection);
            pin(&mut store.lock_connection);
        }
    }
    for store in config.workflow.stores.values_mut() {
        if let WorkflowStore::Database(store) = store {
            pin(&mut store.connection);
        }
    }
}
