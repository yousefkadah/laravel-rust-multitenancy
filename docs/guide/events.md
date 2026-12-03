# Lifecycle & events

## Creating a tenant

`TenantCreating` → row and domains stored → `TenantCreated`, `DomainCreated` →
`CreatingDatabase`/`DatabaseCreated` (`TENANCY_CREATE_DATABASE`) →
`MigratingDatabase`/`DatabaseMigrated` (`TENANCY_MIGRATE_DATABASE`) →
`SeedingDatabase`/`DatabaseSeeded` (`TENANCY_SEED_DATABASE`).

With `TENANCY_QUEUE_LIFECYCLE=true` the database steps run as the queued `SetUpTenant` job. When an
inline step fails, the tenant is removed again and the error returned.

The database steps are the create pipeline's jobs, `create_database`, `migrate_database` and
`seed_database`, one file each in `src/lifecycle/`. Each `TENANCY_*_DATABASE` switch is a
`LifecycleStep`.

## Deleting a tenant

`TenantDeleting` → `DeletingDatabase`/`DatabaseDeleted` (`TENANCY_DELETE_DATABASE`) →
`DomainDeleted` → `TenantDeleted`.

The delete pipeline's jobs are `delete_database` and `delete_domains`; the row is removed after
them.

## Your own lifecycle jobs

Add a job to the end of either pipeline, after the built-in steps:

```rust
TenancyServiceProvider::new()
    .on_create(CreateStripeCustomer)    // after the database is created, migrated and seeded
    .on_delete(CancelSubscription)      // after the database and domains are deleted
```

A job implements `tenancy::lifecycle::LifecycleJob`: a `name`, an optional `should_run`, and
`run`. A failing create job removes the tenant again. Queued with `TENANCY_QUEUE_LIFECYCLE=true`,
your jobs run on the worker too. See [Architecture & extending](./architecture#a-lifecycle-job).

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

The events live in `tenancy::events`, grouped by subject in `tenant`, `domain`, `database` and
`tenancy`, and are re-exported from it. The names match the Laravel Go package.
