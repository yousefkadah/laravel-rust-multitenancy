# Lifecycle & events

## Creating a tenant

`TenantCreating` → row and domains stored → `TenantCreated`, `DomainCreated` →
`CreatingDatabase`/`DatabaseCreated` (`TENANCY_CREATE_DATABASE`) →
`MigratingDatabase`/`DatabaseMigrated` (`TENANCY_MIGRATE_DATABASE`) →
`SeedingDatabase`/`DatabaseSeeded` (`TENANCY_SEED_DATABASE`).

With `TENANCY_QUEUE_LIFECYCLE=true` the database steps run as the queued `SetUpTenant` job. When an
inline step fails, the tenant is removed again and the error returned.

## Deleting a tenant

`TenantDeleting` → `DeletingDatabase`/`DatabaseDeleted` (`TENANCY_DELETE_DATABASE`) →
`DomainDeleted` → `TenantDeleted`.

## Running as a tenant

Every identified request and every `run`: `InitializingTenancy` → `TenancyInitialized` (inside the
tenant) → your code → `EndingTenancy` → `TenancyEnded`.

## Others

`TenantUpdated`, `TenantMaintenanceModeEnabled`/`Disabled`, `PendingTenantCreated`/`Pulled`,
`RollingBackDatabase` (dispatched by `tenants:rollback`), `DatabaseRolledBack` (never dispatched:
migrations are forward-only; kept for the shared contract).

```rust
use laravel::event::{Event, listener};
use tenancy::events::TenantCreated;

#[listener]
pub async fn welcome(event: Event<TenantCreated>) -> laravel::Result<()> {
    tracing::info!(tenant = %event.tenant.id, "New tenant");
    Ok(())
}
```

The names match the Laravel Go package.
