//! Events the package dispatches through Laravel's event system.
//!
//! The names match the sibling package for Laravel Go. Listen to them like any other event:
//!
//! ```no_run
//! use laravel::event::{Event, listener};
//! use tenancy::events::TenantCreated;
//!
//! #[listener]
//! pub async fn welcome_tenant(event: Event<TenantCreated>) -> laravel::Result<()> {
//!     tracing::info!(tenant = %event.tenant.id, "A tenant signed up");
//!     Ok(())
//! }
//! ```
//!
//! Listeners run after the surrounding database transaction commits, as Laravel's events do.

use laravel::event::Event;
use serde::{Deserialize, Serialize};

use crate::tenant::{Domain, Tenant};

macro_rules! tenant_events {
    ($( $(#[$meta:meta])* $name:ident ),* $(,)?) => { $(
        $(#[$meta])*
        #[derive(Debug, Clone, Serialize, Deserialize, Event)]
        pub struct $name {
            /// The tenant the event is about.
            pub tenant: Tenant,
        }
    )* };
}

tenant_events! {
    /// A tenant is about to be stored.
    TenantCreating,
    /// A tenant was stored. Its database is created after this event unless the lifecycle is off.
    TenantCreated,
    /// A tenant's attributes were saved.
    TenantUpdated,
    /// A tenant is about to be deleted.
    TenantDeleting,
    /// A tenant was deleted, with its domains and (unless turned off) its database.
    TenantDeleted,
    /// A tenant's database is about to be created.
    CreatingDatabase,
    /// A tenant's database was created.
    DatabaseCreated,
    /// A tenant's migrations are about to run.
    MigratingDatabase,
    /// A tenant's migrations ran.
    DatabaseMigrated,
    /// A tenant's seeder is about to run.
    SeedingDatabase,
    /// A tenant's seeder ran.
    DatabaseSeeded,
    /// A rollback was requested for a tenant. Laravel Rust migrations are forward-only, so
    /// `tenants:rollback` reports that instead of changing anything.
    RollingBackDatabase,
    /// Never dispatched: Laravel Rust migrations are forward-only. Kept for the shared contract.
    DatabaseRolledBack,
    /// A tenant's database is about to be dropped.
    DeletingDatabase,
    /// A tenant's database was dropped.
    DatabaseDeleted,
    /// Tenancy is about to start for a tenant.
    InitializingTenancy,
    /// Code now runs as the tenant.
    TenancyInitialized,
    /// Tenancy is about to end for a tenant.
    EndingTenancy,
    /// Code no longer runs as the tenant.
    TenancyEnded,
    /// The tenant went into maintenance mode.
    TenantMaintenanceModeEnabled,
    /// The tenant left maintenance mode.
    TenantMaintenanceModeDisabled,
    /// A tenant was created into the pending pool.
    PendingTenantCreated,
    /// A pending tenant was taken from the pool and became a real tenant.
    PendingTenantPulled,
}

/// A domain was added to a tenant.
#[derive(Debug, Clone, Serialize, Deserialize, Event)]
pub struct DomainCreated {
    /// The new domain.
    pub domain: Domain,
}

/// A domain was removed from a tenant.
#[derive(Debug, Clone, Serialize, Deserialize, Event)]
pub struct DomainDeleted {
    /// The removed domain.
    pub domain: Domain,
}
