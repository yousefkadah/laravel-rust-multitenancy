//! Central one-time tokens that let a central admin sign in to a tenant as one of its users.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tenant_user_impersonation_tokens", |table| {
            table.string("token").length(128).primary();
            table
                .string("tenant_id")
                .length(255)
                .index()
                .references("tenants")
                .cascade_on_delete();
            table.string("user_id").length(255);
            table.string("auth_guard").length(255).nullable();
            table.string("redirect_url").length(2048);
            table.timestamp("created_at").nullable();
        })
        .await
}
