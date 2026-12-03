# Tenants & domains

A **tenant** is a row in the central `tenants` table:

| Column | |
| --- | --- |
| `id` | string(255), chosen (`acme`) or a generated lowercase UUIDv7. 1–48 of `[A-Za-z0-9_-]` |
| `data` | JSON object with your attributes; keys starting with `tenancy_` are reserved |
| `created_at`, `updated_at` | timestamps |

A **domain** is a row in `domains`: a full hostname (`acme.com`) or a subdomain label (`acme`,
matched as `acme.<central domain>`), unique, deleted with its tenant.

This schema is shared with the Laravel Go package.

## The Tenancy service

```rust
use tenancy::{NewTenant, Tenancy};

pub async fn example(tenancy: Inject<Tenancy>) -> laravel::Result<()> {
    let tenant = tenancy
        .create(NewTenant::with_id("acme").domain("acme").domain("acme.com").set("plan", "pro"))
        .await?;

    let mut tenant = tenancy.find_or_fail("acme").await?;
    tenant.set("plan", "enterprise");
    tenancy.update(&tenant).await?;

    tenancy.add_domain("acme", "app.acme.com").await?;
    tenancy.remove_domain("acme.com").await?;
    tenancy.delete("acme").await?;
    Ok(())
}
```

Outside handlers, `tenancy::tenancy().await?` resolves the service.

## The current tenant

```rust
if let Some(tenant) = tenancy::current() {
    let plan: Option<String> = tenant.get("plan");
}
```

## Running code as a tenant

```rust
tenancy.run(&tenant, async { Post::query().count().await }).await??;
tenancy::run("acme", async { /* ... */ }).await?;
tenancy.run_for_each(&[], |tenant| async move { Ok(()) }).await?;   // every tenant
tenancy::central(async { /* central DB, even inside a tenant */ }).await?;
```

`run` is how Rust spells stancl's `initialize` / `end`: tenancy starts when the future starts and
ends when it finishes, even if it fails or is dropped.
