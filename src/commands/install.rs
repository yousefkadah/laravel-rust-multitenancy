//! `tenancy:install`.

use laravel::console::{Console, command};

/// Set up multi-tenancy: create the tenant migrations directory and print the next steps.
#[command("tenancy:install")]
pub async fn install(console: &mut Console) -> laravel::Result<()> {
    let base = laravel::config().app.base_path.clone();
    let directory = base.join("database/migrations/tenant");
    tokio::fs::create_dir_all(&directory).await?;
    let keep = directory.join(".gitkeep");
    if !tokio::fs::try_exists(&keep).await? {
        tokio::fs::write(&keep, "").await?;
    }
    console.success("Created database/migrations/tenant for tenant migrations.");
    console.note(
        "Next steps",
        "1. Register the provider in src/app.rs:\n   providers.add(tenancy::TenancyServiceProvider::new()\n       \
         .tenant_migrations(laravel::db::migrations!(\"database/migrations/tenant\")));\n\
         2. Run `migrate` to create the tenants and domains tables.\n\
         3. Wrap your routes in tenancy::routes::central(..) and tenancy::routes::tenant(..).\n\
         4. Create a tenant: `tenants:create acme --domain=acme.localhost`.",
    );
    Ok(())
}
