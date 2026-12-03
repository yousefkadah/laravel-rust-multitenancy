use crate::support::string_enum;

string_enum! {
    /// One step of a tenant's lifecycle. The create pipeline runs `create_database`,
    /// `migrate_database` and `seed_database`; the delete pipeline runs `delete_database` and
    /// `delete_domains`. Each `TENANCY_*_DATABASE` setting switches its step.
    #[non_exhaustive]
    pub enum LifecycleStep("lifecycle step") {
        /// Create the tenant's database (`TENANCY_CREATE_DATABASE`).
        CreateDatabase = "create_database",
        /// Run the tenant migrations (`TENANCY_MIGRATE_DATABASE`).
        MigrateDatabase = "migrate_database",
        /// Run the tenant seeder (`TENANCY_SEED_DATABASE`).
        SeedDatabase = "seed_database",
        /// Drop the tenant's database (`TENANCY_DELETE_DATABASE`).
        DeleteDatabase = "delete_database",
        /// Delete the tenant's domains. Always on.
        DeleteDomains = "delete_domains",
    }
}
