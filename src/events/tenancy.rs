//! Events about running code as a tenant.

tenant_events! {
    /// Tenancy is about to start for a tenant.
    InitializingTenancy,
    /// Code now runs as the tenant.
    TenancyInitialized,
    /// Tenancy is about to end for a tenant.
    EndingTenancy,
    /// Code no longer runs as the tenant.
    TenancyEnded,
}
