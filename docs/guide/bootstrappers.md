# Bootstrappers

Bootstrappers prepare the application for a tenant and undo it afterwards.
`TENANCY_BOOTSTRAPPERS=database,cache,filesystem,queue` lists the built-in ones (all on).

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

### Redis

Redis used through the cache store is prefixed. Direct `laravel::redis` calls aren't; prefix keys
with `tenancy::cache::prefix()` if you use Redis directly.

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

`ScopeSessions` (in the `web` group) records the tenant in the session and empties a session that
belongs to someone else. Database sessions are stored centrally.

## logs

Every log line inside a tenant has `tenant=<id>` from the Laravel context.

## URLs

Laravel Rust builds URLs from the request's origin, so links stay on the tenant's domain. Use
`tenancy::features::url_on(&request, "acme.example.com", "/")` to link across domains.

## Your own

```rust
use futures_util::future::BoxFuture;

struct Search;

impl tenancy::Bootstrapper for Search {
    fn name(&self) -> &'static str { "search" }

    fn bootstrap<'a>(&'a self, tenant: &'a tenancy::Tenant) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move { Ok(()) })
    }
}

tenancy::TenancyServiceProvider::new().bootstrapper(Search);
```
