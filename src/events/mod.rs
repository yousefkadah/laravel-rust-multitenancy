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
//!
//! | File | Events |
//! | --- | --- |
//! | `tenant.rs` | `TenantCreating`, `TenantCreated`, `TenantUpdated`, `TenantDeleting`, `TenantDeleted`, maintenance mode, pending pool |
//! | `database.rs` | `CreatingDatabase` … `DatabaseDeleted`: the lifecycle steps |
//! | `tenancy.rs` | `InitializingTenancy`, `TenancyInitialized`, `EndingTenancy`, `TenancyEnded`: running code as a tenant |
//! | `domain.rs` | `DomainCreated`, `DomainDeleted` |

/// Declares events that carry the tenant they're about.
macro_rules! tenant_events {
    ($( $(#[$meta:meta])* $name:ident ),* $(,)?) => { $(
        $(#[$meta])*
        #[derive(Debug, Clone, serde::Serialize, serde::Deserialize, laravel::event::Event)]
        pub struct $name {
            /// The tenant the event is about.
            pub tenant: crate::tenant::Tenant,
        }
    )* };
}

mod database;
mod domain;
mod tenancy;
mod tenant;

pub use database::*;
pub use domain::*;
pub use tenancy::*;
pub use tenant::*;
