//! The central `domains` table, shared with laravel-go-multitenancy.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("domains", |table| {
            table.id();
            table.string("domain").length(255).unique();
            table
                .string("tenant_id")
                .length(255)
                .index()
                .references("tenants")
                .cascade_on_delete();
            table.timestamps();
        })
        .await
}
