//! The central `tenants` table, shared with laravel-go-multitenancy.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tenants", |table| {
            table.string("id").length(255).primary();
            table.json("data").nullable();
            table.timestamps();
        })
        .await
}
