# Tenant migrations & seeders

Tenant migrations live in their own directory and are registered with the provider:

```rust
tenancy::TenancyServiceProvider::new()
    .tenant_migrations(laravel::db::migrations!("database/migrations/tenant"))
    .tenant_seeder(database::seeders::tenant)
```

- New tenants are migrated (and seeded with `TENANCY_SEED_DATABASE=true`) when created.
- `tenants:migrate` migrates every tenant; `--tenants=a,b`, `--parallel=4`, `--skip-failing`.
- `tenants:migrate-fresh` drops every table first.
- `tenants:seed` runs the tenant seeder.
- `tenants:rollback` explains that Laravel Rust migrations are forward-only: write a new
  migration that undoes the change.

Central `migrate` never touches tenant databases.
