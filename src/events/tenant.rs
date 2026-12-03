//! Events about the tenant record.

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
    /// The tenant went into maintenance mode.
    TenantMaintenanceModeEnabled,
    /// The tenant left maintenance mode.
    TenantMaintenanceModeDisabled,
    /// A tenant was created into the pending pool.
    PendingTenantCreated,
    /// A pending tenant was taken from the pool and became a real tenant.
    PendingTenantPulled,
}
