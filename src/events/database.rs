//! Events about a tenant's database: the lifecycle steps.

tenant_events! {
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
}
