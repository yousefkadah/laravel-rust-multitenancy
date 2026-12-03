# What's automatic

✅ automatic · ⚠️ one small manual step · ❌ not yet

| | Area | |
| --- | --- | --- |
| ✅ | Database | The tenant's connection is the default connection inside tenant requests: models, query builder, `db::query!`, transactions, validation rules, seeders |
| ✅ | Identification | Global middleware, before the session |
| ✅ | Cache | The default store is wrapped; every key gets `tenant_<id>_` — `get`, `remember`, locks, rate limiting, the `cache` session driver |
| ✅ | Sessions | Pinned to their tenant |
| ✅ | Logs | `tenant=<id>` on every line |
| ✅ | Queue context | Jobs, listeners, notifications, workflows carry the tenant; `current()`, cache prefix and storage work on the worker |
| ✅ | Framework tables | Jobs, failed jobs, batches, database sessions/cache and workflows stay central |
| ✅ | Console | `tenants:run <any command>` |
| ✅ | URLs | Generated from the request host |
| ⚠️ | Queued jobs' database | Add `tenancy::queue::tenant_aware` to the job's `middleware()` |
| ⚠️ | Files | Use `tenancy::storage` instead of `laravel::storage` |
| ⚠️ | Single-database models | `BelongsToTenant` + hooks + `.scope(single_db::scope)` |
| ⚠️ | Custom domains in production | Add them to trusted hosts |
| ⚠️ | Impersonation login | Your handler logs the user in |
| ❌ | Resource syncing, PostgreSQL RLS, per-tenant DB users | [Roadmap](./roadmap) |

## Why the ⚠️ items

- **Jobs:** Laravel Rust runs every job in a fresh scope and has no global job middleware, so the
  database default can't be set from outside the job. Context values *do* travel, which is why
  everything except the database already works without the middleware.
- **Files:** Laravel Rust builds disks once for the whole application and has no custom disk
  drivers, so a package can't re-root `laravel::storage`.
- **Single database:** Laravel Rust models have hooks but no global query scopes.
