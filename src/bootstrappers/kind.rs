use crate::support::string_enum;

string_enum! {
    /// The built-in bootstrappers, switched on by name with `TENANCY_BOOTSTRAPPERS`
    /// (default `database,cache,filesystem,queue`).
    ///
    /// Each kind has one [`Bootstrapper`](crate::bootstrappers::Bootstrapper), kept in the
    /// [`BootstrapperRegistry`](crate::bootstrappers::BootstrapperRegistry), and runs in the
    /// order listed here.
    #[non_exhaustive]
    pub enum BootstrapperKind("bootstrapper") {
        /// The tenant's connection becomes the default connection.
        Database = "database",
        /// Keys of the default cache store get the tenant's prefix.
        Cache = "cache",
        /// [`tenancy::storage`](crate::storage) disks are rooted in the tenant's directory.
        Filesystem = "filesystem",
        /// Queued work dispatched by the tenant carries it to the worker.
        Queue = "queue",
        /// Database sessions are stored in the tenant's database instead of the central one.
        Session = "session",
        /// [`bootstrappers::redis::key`](crate::bootstrappers::redis::key) prefixes Redis keys
        /// per tenant.
        Redis = "redis",
        /// The tenant's code runs inside a `tracing` span that names the tenant.
        Log = "log",
        /// [`bootstrappers::url`](crate::bootstrappers::url) builds URLs on the tenant's domain.
        Url = "url",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_parse() {
        assert_eq!(" Cache ".parse(), Ok(BootstrapperKind::Cache));
        assert!("search".parse::<BootstrapperKind>().is_err());
        assert_eq!(BootstrapperKind::ALL.len(), 8);
    }
}
