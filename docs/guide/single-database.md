# Single-database tenancy

All tenants share tables; a `tenant_id` column tells rows apart. Turn off the `database`
bootstrapper (`TENANCY_BOOTSTRAPPERS=cache,filesystem,queue`) and mark tenant-owned models:

```rust
use laravel::model::{Changes, Column, Draft, Hooks, model};
use tenancy::single_db::{self, BelongsToTenant};

#[model(hooks)]
pub struct Post {
    pub id: i64,
    pub tenant_id: String,
    pub title: String,
}

impl BelongsToTenant for Post {
    fn tenant_column() -> Column<Self, String> {
        Post::tenant_id
    }
}

impl Hooks for Post {
    async fn creating(post: &mut Draft<Self>) -> laravel::Result<()> {
        single_db::fill(post)        // sets tenant_id
    }

    async fn updating(&mut self, _: &Changes<Self>) -> laravel::Result<()> {
        single_db::guard(self)       // 404 for another tenant's row
    }

    async fn deleting(&self) -> laravel::Result<()> {
        single_db::guard(self)
    }
}

let posts = Post::query().scope(single_db::scope).get().await?;
```

Laravel Rust has no global query scopes, so reads go through `.scope(single_db::scope)`. In the
central application `scope` doesn't filter and `fill` leaves the column alone.

Models scoped through a parent (stancl's `BelongsToPrimaryModel`) need no helper: filter by the
parent's ID, which already belongs to the tenant.

Validation: add the tenant to `unique`/`exists` rules yourself, or use multi-database tenancy,
where the rules run on the tenant's database automatically.

PostgreSQL row-level security, which would make this fully automatic, is on the [roadmap](./roadmap).
