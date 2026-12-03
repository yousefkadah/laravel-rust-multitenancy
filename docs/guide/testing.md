# Testing

The helpers in `tenancy::testing` are behind the `testing` feature, so they never ship in your
application. Enable it for tests only:

```toml
[dev-dependencies]
laravel-rust-multitenancy = { version = "0.1", features = ["testing"] }
```

| Helper | |
| --- | --- |
| `create_tenant(id, &[domains])` | create a tenant, its database created and migrated |
| `act_as(&tenant, future)` | run `future` as the tenant |
| `delete_all_tenants()` | delete every tenant and its database |

Test requests pick the tenant from the URL's host:

```rust
use laravel::testing::prelude::*;

#[laravel::test(app = create)]
async fn tenants_see_their_own_posts(app: Application) -> laravel::Result<()> {
    app.command("migrate").await.assert_successful();
    let acme = tenancy::testing::create_tenant("acme", &["acme.localhost"]).await?;

    app.get("http://acme.localhost/posts").await.assert_ok();

    tenancy::testing::act_as(&acme, async {
        // assertions against acme's database
    })
    .await?;
    Ok(())
}
```

Use a temporary directory as the test application's base path, and point `DATABASE_URL` at a
SQLite file in it, so tenant databases are created there too. Avoid `refresh_database`: it pins
every connection into one transaction, while tenancy creates databases.

The package's own suite (`cargo test`) is split by concern, `tests/identification.rs`,
`isolation.rs`, `lifecycle.rs`, `commands.rs`, `features.rs` and `single_db.rs`, and proves that
databases, cache keys, files and queued jobs are isolated between tenants. The database managers are also tested against real
PostgreSQL and MySQL servers when `TENANCY_TEST_POSTGRES_URL` and `TENANCY_TEST_MYSQL_URL` are set.
