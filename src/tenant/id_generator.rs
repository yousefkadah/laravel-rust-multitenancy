//! How tenants created without an ID get one.

/// Makes IDs for tenants created without one, such as by
/// [`NewTenant::new`](crate::NewTenant::new) or the pending pool.
///
/// Generated IDs are checked with [`validate_id`](crate::tenant::validate_id) like any other, so
/// they must be 1-48 ASCII letters, digits, `_` or `-`. Register your own with
/// [`TenancyServiceProvider::id_generator`](crate::TenancyServiceProvider::id_generator); a
/// closure works too:
///
/// ```no_run
/// tenancy::TenancyServiceProvider::new()
///     .id_generator(|| format!("t{}", uuid::Uuid::new_v4().simple()));
/// ```
pub trait IdGenerator: Send + Sync + 'static {
    /// A new, unused tenant ID.
    fn generate(&self) -> String;
}

/// The default: a lowercase UUIDv7, which sorts by creation time.
#[derive(Debug, Clone, Copy, Default)]
pub struct UuidV7Generator;

impl IdGenerator for UuidV7Generator {
    fn generate(&self) -> String {
        uuid::Uuid::now_v7().to_string()
    }
}

impl<F> IdGenerator for F
where
    F: Fn() -> String + Send + Sync + 'static,
{
    fn generate(&self) -> String {
        self()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuids_are_valid_tenant_ids() {
        let id = UuidV7Generator.generate();
        assert!(crate::tenant::validate_id(&id).is_ok());
        assert_ne!(id, UuidV7Generator.generate());
    }

    #[test]
    fn closures_generate_ids() {
        let generator = || "fixed".to_owned();
        assert_eq!(IdGenerator::generate(&generator), "fixed");
    }
}
