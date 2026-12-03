use crate::support::string_enum;

string_enum! {
    /// How PostgreSQL keeps tenants apart (`TENANCY_POSTGRES_MODE`).
    #[derive(Default)]
    pub enum PostgresMode("PostgreSQL mode") {
        /// A database per tenant on the same server. The default.
        #[default]
        Database = "database",
        /// A schema per tenant inside the central database, selected with `search_path`.
        Schema = "schema",
    }
}
