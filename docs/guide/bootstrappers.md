# Bootstrappers

Bootstrappers prepare the application for a tenant and undo it afterwards. Each built-in one is a
`tenancy::BootstrapperKind`, lives in its own file in `src/bootstrappers/`, and is switched on by
name in `TENANCY_BOOTSTRAPPERS`:

| Kind | On by default | While a tenant is active |
| --- | --- | --- |
| `database` | ✅ | The tenant's connection is the default connection |
| `cache` | ✅ | Keys of the default cache store get the tenant's prefix |
| `filesystem` | ✅ | `tenancy::storage` disks are rooted in the tenant's directory |
| `queue` | ✅ | Queued work dispatched by the tenant carries it to the worker |
| `session` | | Database sessions are stored in the tenant's database |
| `redis` | | `tenancy::bootstrappers::redis::key` prefixes Redis keys |
| `log` | | The tenant's code runs inside a `tracing` span naming the tenant |
| `url` | | `tenancy::bootstrappers::url::to` builds URLs on the tenant's domain |

They run in that order. An unknown name stops the application at startup.

## database

Registers the tenant's connection (lazily, in a bounded LRU) and runs the tenant's code with it as
the default connection (`db::using_connection`). See [Multi-database tenancy](./database).

## cache

At startup the provider wraps the default store (`CACHE_STORE`) in a store named `tenancy` and
makes it the default. While a tenant is active, every key gets `TENANCY_CACHE_PREFIX`
(`tenant_%tenant%_`). Named stores (`cache::store("redis")`) stay shared.
Set `TENANCY_CACHE_WRAP_DEFAULT=false` to opt out.

- Flushing inside a tenant empties the whole underlying store (stores can't list keys by prefix).
- Locks are stored as values under `lock:` keys using the store's atomic `add`.

## redis

Redis used through the cache store is prefixed by `cache`. Laravel Rust's Redis connections are
shared by the whole application, so direct `laravel::redis` calls can't be re-prefixed for you.
With `redis` enabled, wrap the keys you use:

```rust
// In tenant `acme`: `tenant_acme_leaderboard`. Unchanged in the central app.
let key = tenancy::bootstrappers::redis::key("leaderboard");
```

## filesystem

```rust
tenancy::storage::put("reports/monthly.csv", csv).await?;      // storage/app/private/tenantacme/...
let disk = tenancy::storage::disk("public")?;                   // rooted in public/tenantacme
let key = tenancy::storage::path("avatars/1.png");              // "tenantacme/avatars/1.png" for S3
```

Local disks in `TENANCY_FILESYSTEM_DISKS` are re-rooted under `TENANCY_FILESYSTEM_SUFFIX`.

## queue

The tenant travels on the Laravel context into everything dispatched. On the worker:

```rust
#[job]
impl SendInvoice {
    fn middleware(&self) -> impl IntoMiddleware {
        tenancy::queue::tenant_aware
    }

    async fn handle(self) -> laravel::Result<()> {
        // the tenant's database
        Ok(())
    }
}
```

Carry IDs rather than tenant models: Laravel restores a job's models before middleware runs.

## session

`ScopeSessions` (in the `web` group, always on) records the tenant in the session and empties a
session that belongs to someone else.

Database sessions are stored centrally by default. With `session` enabled they're stored in the
tenant's database: every tenant database then needs a `sessions` table, and identification must
run before the session starts (any mode but `path`).

## log

Every Laravel log line inside a tenant has `tenant=<id>` from the Laravel context, whether `log`
is enabled or not. With `log` enabled, the tenant's code also runs inside a `tracing` span named
`tenant`, so every `tracing` event, the framework's and libraries' included, carries the tenant.

## url

Laravel Rust builds URLs from the request's origin, so links in responses stay on the tenant's
domain. Mails and notifications, often sent from queued jobs, have no request; with `url`
enabled, build their links on the tenant's domain:

```rust
// In tenant `acme` with the domain `acme.example.com`, APP_URL=https://example.com:
let url = tenancy::bootstrappers::url::to("/invoices/42").await?;   // https://acme.example.com/invoices/42
```

Use `tenancy::features::url_on(&request, "acme.example.com", "/")` to link across domains.

## Your own

A bootstrapper describes its change on the `TenantScope` it gets (`use_connection`,
`propagate_to_queue`, `instrument`, `keep`) and the package applies it to exactly the tenant's
code, so concurrent tenants never see each other's:

```rust
use futures_util::future::BoxFuture;
use tenancy::bootstrappers::{Bootstrapper, TenantScope};

struct Search;

impl Bootstrapper for Search {
    fn name(&self) -> &'static str { "search" }

    fn bootstrap<'a>(&'a self, scope: &'a mut TenantScope) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            tracing::debug!(tenant = %scope.tenant().id, "searching the tenant's index");
            Ok(())
        })
    }
}

tenancy::TenancyServiceProvider::new().bootstrapper(Search);
```

Your own bootstrappers always run, after the enabled built-in ones. To replace a built-in one,
register yours under its kind: `.bootstrapper_for(BootstrapperKind::Log, MyLog)`. `configure` and
`register` hook into startup, and `revert` undoes `bootstrap`; all three do nothing by default.
See [Architecture & extending](./architecture#a-bootstrapper).
