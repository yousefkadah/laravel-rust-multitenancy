use laravel::model::{Column, Model};

/// A model whose rows belong to a tenant.
pub trait BelongsToTenant: Model {
    /// The column holding the owning tenant's ID, such as `Post::tenant_id`.
    fn tenant_column() -> Column<Self, String>;
}
