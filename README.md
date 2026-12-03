# Laravel Rust Multitenancy

[![CI](https://github.com/yousefkadah/laravel-rust-multitenancy/actions/workflows/ci.yml/badge.svg)](https://github.com/yousefkadah/laravel-rust-multitenancy/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/laravel-rust-multitenancy.svg)](https://crates.io/crates/laravel-rust-multitenancy)
[![docs.rs](https://img.shields.io/docsrs/laravel-rust-multitenancy)](https://docs.rs/laravel-rust-multitenancy)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE.md)

**Automatic multi-tenancy for [Laravel Rust](https://crates.io/crates/laravel-rust).** Install one
service provider, split your routes into central and tenant routes, and your ordinary application
code — models, the query builder, `db::query!`, the cache, sessions, logs, queued jobs — runs
against the right tenant without you passing tenant IDs around.

📖 **Documentation: <https://yousefkadah.github.io/laravel-rust-multitenancy/>**

> [!IMPORTANT]
> **Community package — not affiliated with or endorsed by Laravel.** It's inspired by the ideas
> of [stancl/tenancy](https://tenancyforlaravel.com) for PHP, written from scratch for Laravel
> Rust.

> [!WARNING]
> **Beta.** Laravel Rust is 0.x (first released 2026-12-01), and so is this package. Expect
> breaking changes until 1.0. Pin exact versions.

Also available for Go: **[laravel-go-multitenancy](https://github.com/yousefkadah/laravel-go-multitenancy)**.
Both packages share one central schema, the same `TENANCY_*` settings, command names and event
names, so a Rust service and a Go service can share one tenant registry.

## Contents

- [What's automatic](#whats-automatic)
- [Installation](#installation)
- [Quickstart](#quickstart)
- [Tenants and domains](#tenants-and-domains)
- [Identification](#identification)
- [Bootstrappers](#bootstrappers)
- [Databases](#databases)
- [Single-database tenancy](#single-database-tenancy)
- [Lifecycle and events](#lifecycle-and-events)
- [Console commands](#console-commands)
- [Features](#features)
- [Testing](#testing)
- [Configuration](#configuration)
- [Architecture & extending](#architecture--extending)
- [Feature matrix (vs. stancl/tenancy)](#feature-matrix)
- [Roadmap](#roadmap)

## What's automatic

✅ automatic · ⚠️ one small manual step · ❌ not yet

| | | |
| --- | --- | --- |
| ✅ | **Database** | Inside a tenant request, the tenant's connection *is* the default connection: models, the query builder, `db::query!`, transactions, validation `unique`/`exists` rules and seeders all use it. |
| ✅ | **Identification** | Global middleware identifies the tenant before the session starts, so sessions and auth already run inside the tenant. |
| ✅ | **Cache** | The default cache store is wrapped: every key gets `tenant_<id>_` while a tenant is active — `cache::get`, `remember`, locks, rate limiting and the `cache` session driver. |
| ✅ | **Sessions** | Sessions are pinned to their tenant; a session from one tenant is emptied before another can read it. |
| ✅ | **Logs** | Every log line written inside a tenant carries `tenant=<id>`. |
| ✅ | **Queue context** | Jobs, listeners, notifications and workflows dispatched inside a tenant carry it to the worker: `tenancy::current()`, the cache prefix and tenant storage work there. |
| ✅ | **Framework tables** | Queued jobs, failed jobs, batches, database sessions/cache and workflows stay on the central connection, so a worker finds jobs a tenant dispatched. |
| ✅ | **Console** | `tenants:run <command>` runs *any* command once per tenant, fully scoped. |
| ✅ | **URLs** | URLs are generated from the request's own host, so links stay on the tenant's domain. |
| ⚠️ | **Queued jobs' database** | Laravel Rust starts each job in a fresh scope. Add one line — `tenancy::queue::tenant_aware` in the job's `middleware()` — and `handle` runs on the tenant's database. |
| ⚠️ | **Files** | Laravel Rust builds disks once per app, so use `tenancy::storage` instead of `laravel::storage` (same functions); files land in `storage/app/private/tenant<id>/`. |
| ⚠️ | **Single-database models** | No global scopes in the framework: implement `BelongsToTenant` and call `single_db::fill`/`guard` in the model's hooks; query with `.scope(single_db::scope)`. |
| ⚠️ | **Custom domains in production** | Add tenant domains to Laravel's trusted hosts (`TrustHosts`), as for any extra domain. |
| ⚠️ | **Impersonation login** | The package issues and checks the one-time token; your 3-line handler logs the user in (packages can't use the app's auth guard). |
| ❌ | **Resource syncing, PostgreSQL RLS, per-tenant DB users** | On the [roadmap](#roadmap). |

## Installation

```shell
cargo add laravel-rust-multitenancy
```

Enable the database driver your app uses (Cargo unifies it with the app's own `laravel-rust`
features): `--features sqlite`, `postgres` or `mysql`. The library's name is `tenancy`.

Register the provider in `src/app.rs`:

```rust
use laravel::Application;

Application::configure()
    .with_providers(|providers| {
        providers.add(
            tenancy::TenancyServiceProvider::new()
                .tenant_migrations(laravel::db::migrations!("database/migrations/tenant"))
                .tenant_seeder(database::seeders::tenant),
        );
    })
```

Then create the tenant migrations directory and the central tables:

```shell
laravel tenancy:install
laravel migrate
```

Add `println!("cargo::rerun-if-changed=database/migrations/tenant");` to your `build.rs`.

## Quickstart

```rust
// src/routes/web.rs
use laravel::prelude::*;

pub fn routes(route: &mut Router) {
    // localhost / example.com: landing page and sign-up
    tenancy::routes::central(route, |route| {
        route.get("/", pages::welcome);
        route.post("/register", tenants::store);
    });

    // acme.localhost, acme.com, ...: the tenant's own app
    tenancy::routes::tenant(route, |route| {
        route.get("/", dashboard::show);
        route.resource("posts", posts::resource());
    });
}
```

```rust
// A handler in the tenant app: nothing tenant-specific in it.
pub async fn index() -> laravel::Result<Json<Vec<Post>>> {
    Ok(Json(Post::query().get().await?)) // reads the tenant's own `posts` table
}
```

```shell
laravel tenants:create acme --domain=acme.localhost
curl http://acme.localhost:8000/
```

Creating a tenant creates its database, runs the tenant migrations and (optionally) the seeder.

## Tenants and domains

A tenant has a string `id` (`acme`, or a generated lowercase UUIDv7), a JSON `data` object for
your own attributes, and timestamps. Domains are full hostnames (`acme.com`) or subdomain labels
(`acme`, matched as `acme.<central domain>`).

```rust
use tenancy::{NewTenant, Tenancy};

let tenant = tenancy
    .create(NewTenant::with_id("acme").domain("acme").domain("acme.com").set("plan", "pro"))
    .await?;

let plan: Option<String> = tenant.get("plan");
tenancy.add_domain("acme", "app.acme.com").await?;
tenancy.delete("acme").await?;            // drops the database too
```

Inside a request, `tenancy::current()` returns the tenant. Run code as a tenant, or centrally:

```rust
tenancy.run(&tenant, async { /* tenant's database, cache, files */ }).await?;
tenancy::central(async { /* central database, even inside a tenant */ }).await?;
tenancy.run_for_each(&[], |tenant| async move { /* each tenant */ Ok(()) }).await?;
```

## Identification

`TENANCY_IDENTIFICATION` picks how requests find their tenant. All but `path` and `manual` run
as global middleware, before the session.

| Mode | Reads |
| --- | --- |
| `domain_or_subdomain` (default) | a subdomain of a central domain, else the full host |
| `domain` | the full host |
| `subdomain` | `<label>.<central domain>` |
| `path` | the `{tenant}` route parameter (`routes::tenant_path` adds the `/{tenant}` prefix) |
| `request_data` | the `X-Tenant` header, then `?tenant=` |
| `origin` | the `Origin` header's host (SPAs calling an API) |
| `manual` | nothing: attach `InitializeTenancyByDomain` & co. to the routes you choose |

Hosts in `TENANCY_CENTRAL_DOMAINS` are central. A host or ID that matches no tenant is a `404`.
With `path`, `request_data` and `origin`, central and tenant routes share a host, so give them
different paths.
Middleware: `InitializeTenancyBy{Domain,Subdomain,DomainOrSubdomain,Path,RequestData,OriginHeader}`,
`PreventAccessFromCentralDomains`, `PreventAccessFromUnwantedDomains`, `CentralDomainsOnly`,
`ScopeSessions`. Lookups can be cached in memory with `TENANCY_RESOLVER_CACHE_TTL`.

Each mode is an `IdentificationStrategy` with its own `Resolver`. Replace one with
`.resolver(IdentificationStrategy::RequestData, MyResolver)`, and answer unknown tenants with
`.on_tenant_not_found(|error: TenancyError, request: Request| async { .. })` instead of a `404`.

## Bootstrappers

Each is a `BootstrapperKind` switched on by name in `TENANCY_BOOTSTRAPPERS`:

| Kind | Default | While a tenant is active |
| --- | --- | --- |
| `database` | on | the tenant's connection is the default connection |
| `cache` | on | keys of the default cache store get the tenant's prefix |
| `filesystem` | on | `tenancy::storage` disks are rooted in the tenant's directory |
| `queue` | on | queued work dispatched by the tenant carries it to the worker |
| `session` | off | database sessions are stored in the tenant's database |
| `redis` | off | `bootstrappers::redis::key("k")` prefixes direct Redis keys |
| `log` | off | the tenant's code runs inside a `tracing` span naming the tenant |
| `url` | off | `bootstrappers::url::to("/path")` builds URLs on the tenant's domain |

Add your own by implementing `tenancy::Bootstrapper`: its `bootstrap` describes the change on a
`TenantScope` (`use_connection`, `propagate_to_queue`, `instrument`, `keep`), which the package
applies to exactly the tenant's code. Register it with `.bootstrapper(..)`, or replace a built-in
one with `.bootstrapper_for(BootstrapperKind::Log, ..)`.

## Databases

| Driver | A tenant gets |
| --- | --- |
| SQLite | the file `<TENANCY_SQLITE_DIRECTORY>/tenant<id>.sqlite` |
| PostgreSQL | the database `tenant<id>` (or the schema, with `TENANCY_POSTGRES_MODE=schema`) |
| MySQL / MariaDB | the database `tenant<id>` (utf8mb4) |

Per-tenant overrides live in the tenant's `data`: `tenancy_db_name`, `tenancy_db_connection`
(template connection), `tenancy_db_username`, `tenancy_db_password`, `tenancy_db_host`, and
`tenancy_create_database: false` for a database you manage yourself. Every name is checked against
`[A-Za-z0-9_-]` and quoted before it reaches SQL. Tenant connections are registered lazily and
kept in a bounded LRU (`TENANCY_DB_MAX_TENANT_CONNECTIONS`).

Tenant migrations live in their own directory and only `tenants:migrate` runs them; the central
`migrate` never does. Each driver has a `DatabaseManager`; replace one with
`.database_manager(DatabaseDriver::MySql, MyManager)`.

## Single-database tenancy

```rust
#[model(hooks)]
pub struct Post { pub id: i64, pub tenant_id: String, pub title: String }

impl tenancy::single_db::BelongsToTenant for Post {
    fn tenant_column() -> laravel::model::Column<Self, String> { Post::tenant_id }
}

impl Hooks for Post {
    async fn creating(post: &mut Draft<Self>) -> laravel::Result<()> { tenancy::single_db::fill(post) }
    async fn updating(&mut self, _: &Changes<Self>) -> laravel::Result<()> { tenancy::single_db::guard(self) }
    async fn deleting(&self) -> laravel::Result<()> { tenancy::single_db::guard(self) }
}

let posts = Post::query().scope(tenancy::single_db::scope).get().await?;
```

## Lifecycle and events

`create` → `TenantCreating`, `TenantCreated`, `DomainCreated` → `CreatingDatabase`/`DatabaseCreated`
→ `MigratingDatabase`/`DatabaseMigrated` → `SeedingDatabase`/`DatabaseSeeded` (each step toggled by
`TENANCY_CREATE_DATABASE`, `_MIGRATE_DATABASE`, `_SEED_DATABASE`; `TENANCY_QUEUE_LIFECYCLE=true`
runs it as a queued job). If a step fails, the tenant is removed again.
`delete` → `TenantDeleting` → `DeletingDatabase`/`DatabaseDeleted` → `DomainDeleted` → `TenantDeleted`.
Each request or `run` → `InitializingTenancy`, `TenancyInitialized`, `EndingTenancy`, `TenancyEnded`.
Also: `TenantUpdated`, `TenantMaintenanceModeEnabled/Disabled`, `PendingTenantCreated/Pulled`,
`RollingBackDatabase`/`DatabaseRolledBack`. Listen with `#[listener]` as for any event.

The database steps are `LifecycleJob`s in a pipeline. Add your own after them with
`.on_create(CreateStripeCustomer)` and `.on_delete(CancelSubscription)`.

## Console commands

| Command | |
| --- | --- |
| `tenancy:install` | create `database/migrations/tenant` and print the setup steps |
| `tenants:list [--pending]` | tenants, domains, state |
| `tenants:create [id] --domain=.. --data='{..}'` | create a tenant (runs the lifecycle) |
| `tenants:delete <id>..` | delete tenants and their databases |
| `tenants:migrate [--fresh]` | run tenant migrations |
| `tenants:migrate-fresh` | drop all tables, migrate |
| `tenants:rollback` | explains that Laravel Rust migrations are forward-only |
| `tenants:seed` | run the tenant seeder |
| `tenants:run <command..>` | run any command once per tenant, fully scoped |
| `tenants:down --secret=.. --message=..` / `tenants:up` | per-tenant maintenance mode |
| `tenants:pending-create --count=N` / `tenants:pending-clear` | the pending tenant pool |
| `tenants:domains list\|add\|remove` | manage domains |

Common flags: `--tenants=a,b`, `--skip-failing`, `--parallel=N`.

## Features

- **Maintenance mode** per tenant (`503`, bypass with `?bypass=<secret>` which sets a cookie).
- **Pending tenants**: `tenants:pending-create` prepares databases ahead; `create` without an ID
  takes one from the pool.
- **Tenant assets**: `GET /tenancy/assets/{path}` serves the tenant's `public` disk;
  `features::tenant_asset(path)` and `global_asset(path)` build URLs.
- **Impersonation**: `features::impersonate(&tenant, user_id, "/dashboard", None)` makes a one-time
  token (`TENANCY_IMPERSONATION_TTL`, default 60 s); `features::consume_impersonation(token)` in your
  tenant route validates it.
- **Tenant settings**: `features::setting("mail_from", default)` reads the current tenant's data.
- **Cross-domain URLs**: `features::url_on(&request, "acme.example.com", "/dashboard")`.
- **Universal routes**: `routes::universal` for pages that work centrally and in tenants.

## Testing

The helpers are behind the `testing` feature: add
`laravel-rust-multitenancy = { version = "0.1", features = ["testing"] }` to `[dev-dependencies]`.

```rust
let tenant = tenancy::testing::create_tenant("acme", &["acme.localhost"]).await?;
app.get("http://acme.localhost/posts").await.assert_ok();
tenancy::testing::act_as(&tenant, async { /* assert on the tenant's database */ }).await?;
```

Test requests pick the tenant from the URL's host. The package's own suite proves isolation of
databases, cache keys, locks, rate limits, files and queued jobs on SQLite, and runs the same
flow against PostgreSQL (database and schema modes) and MySQL when `TENANCY_TEST_POSTGRES_URL` /
`TENANCY_TEST_MYSQL_URL` are set. A runnable app lives in [`examples/domain_tenancy`](examples/domain_tenancy/main.rs):

```shell
cargo run --example domain_tenancy --features sqlite -- migrate
cargo run --example domain_tenancy --features sqlite -- tenants:create acme --domain=acme
cargo run --example domain_tenancy --features sqlite -- serve
curl http://acme.localhost:8000/projects
```

## Configuration

| Env | Default | |
| --- | --- | --- |
| `TENANCY_CENTRAL_DOMAINS` | `localhost,127.0.0.1` | central hosts |
| `TENANCY_BOOTSTRAPPERS` | `database,cache,filesystem,queue` | bootstrappers to run (also `session`, `redis`, `log`, `url`) |
| `TENANCY_DB_PREFIX` / `TENANCY_DB_SUFFIX` | `tenant` / `` (SQLite: `.sqlite`) | tenant database name |
| `TENANCY_DB_TEMPLATE_CONNECTION` | central | connection tenant databases copy |
| `TENANCY_POSTGRES_MODE` | `database` | `database` or `schema` |
| `TENANCY_CACHE_PREFIX` | `tenant_%tenant%_` | cache key prefix |
| `TENANCY_FILESYSTEM_SUFFIX` | `tenant%tenant%` | per-tenant directory |
| `TENANCY_HEADER` / `TENANCY_QUERY_PARAMETER` / `TENANCY_PATH_PARAMETER` | `X-Tenant` / `tenant` / `tenant` | identification inputs |
| `TENANCY_RESOLVER_CACHE_TTL` | `0` | seconds to cache lookups |
| `TENANCY_CREATE_DATABASE` / `_MIGRATE_DATABASE` / `_SEED_DATABASE` / `_DELETE_DATABASE` | `true`/`true`/`false`/`true` | lifecycle steps |
| `TENANCY_QUEUE_LIFECYCLE` | `false` | run the create pipeline as a job |
| `TENANCY_IDENTIFICATION` *(Rust)* | `domain_or_subdomain` | see [Identification](#identification) |
| `TENANCY_CENTRAL_CONNECTION` *(Rust)* | app default | connection holding `tenants` |
| `TENANCY_DB_MAX_CONNECTIONS` *(Rust)* | `5` | pool size per tenant |
| `TENANCY_DB_MAX_TENANT_CONNECTIONS` *(Rust)* | `100` | tenant connections kept open |
| `TENANCY_SQLITE_DIRECTORY` *(Rust)* | central file's dir | SQLite tenant files |
| `TENANCY_FILESYSTEM_DISKS` *(Rust)* | `local,public` | disks `tenancy::storage` scopes |
| `TENANCY_CACHE_WRAP_DEFAULT` *(Rust)* | `true` | wrap the default cache store |
| `TENANCY_IMPERSONATION_TTL` *(Rust)* | `60` | token lifetime in seconds |

Every field can also be changed in code: `config.section_mut::<tenancy::TenancyConfig>()`. The
settings that pick from a set are parsed into enums and checked at startup, so a typo stops the
application with the valid values listed.

## Architecture & extending

One folder per concern, one implementation per file, and every extension point a trait with an
enum-keyed registry. Everything the package does by default is registered the same way yours is.

| Folder | Extension point | Keyed by | Register with |
| --- | --- | --- | --- |
| `identification/` | `Resolver`, `TenantNotFoundHandler` | `IdentificationStrategy` | `.resolver(..)`, `.on_tenant_not_found(..)` |
| `bootstrappers/` | `Bootstrapper` | `BootstrapperKind` | `.bootstrapper(..)`, `.bootstrapper_for(..)` |
| `database/` | `DatabaseManager` | `DatabaseDriver` | `.database_manager(..)` |
| `lifecycle/` | `LifecycleJob` | `LifecycleStep` | `.on_create(..)`, `.on_delete(..)` |
| `features/` | `Feature` | — | `.feature(..)` |
| `tenant/` | `TenantRepository`, `IdGenerator` | — | `.repository(..)`, `.id_generator(..)` |

Caching is a decorator: `CachedResolver` (on with `TENANCY_RESOLVER_CACHE_TTL`) and
`CachedTenantRepository`. Every failure is a `TenancyError` variant with an HTTP status.
`use tenancy::prelude::*;` brings in the everyday types and every trait.

See [ARCHITECTURE.md](ARCHITECTURE.md) for the folder map and request flow, and the
[Architecture & extending](https://yousefkadah.github.io/laravel-rust-multitenancy/guide/architecture)
guide for a recipe per extension point.

## Feature matrix

Concepts from stancl/tenancy v3/v4 and where they stand here.

**Tier 1** — ✅ tenant & domain models + central migrations · ✅ custom or UUIDv7 IDs · ✅ JSON
`data` attributes · ✅ identification by domain / subdomain / domain-or-subdomain / path / request
data / Origin · ✅ central domains · ✅ `PreventAccessFromCentralDomains`, `PreventAccessFromUnwantedDomains`
· ✅ cached resolvers (in-process TTL, invalidated on change) · ✅ early (global) identification ·
✅ run / run_for_each / central (⚠️ initialize/end are scoped `run`, Rust has no ambient globals) ·
✅ database, cache, queue-context, session, log bootstrappers · ⚠️ filesystem (`tenancy::storage`) ·
⚠️ redis prefix (automatic through the cache store; direct calls wrap keys with `redis::key`) ·
⚠️ URL bootstrapper (`url::to` for links outside a request) · ✅ custom bootstrappers, resolvers,
database managers and lifecycle jobs · ✅ SQLite / PostgreSQL / PostgreSQL schema / MySQL /
MariaDB managers · ✅ per-tenant DB overrides · ✅ lifecycle sync or queued · ✅ full event set ·
✅ tenant migrations + seeders · ✅ commands · ⚠️ single-db `BelongsToTenant` (hooks + scope) · ❌
`BelongsToPrimaryModel` · ⚠️ scoped validation (via the tenant connection; single-db needs explicit
`tenant_id` in rules) · ✅ testing helpers.

**Tier 2** — ✅ tenant-aware URLs (from the request host) · ✅ tenant assets + `tenant_asset` /
`global_asset` · ⚠️ impersonation (token issued/validated; the login is your handler) · ⚠️ tenant
config (`features::setting`, no per-request config mutation in Laravel Rust) · ✅ cross-domain URLs ·
✅ universal routes · ✅ maintenance mode · ✅ pending pool · ✅ `--parallel`, `--skip-failing` ·
✅ `tenants:migrate-fresh` · ✅ `tenancy:install` · ❌ storage symlinks · ❌ resource syncing.

**Tier 3** — ❌ PostgreSQL RLS · ❌ per-tenant MySQL users · ❌ broadcasting / search prefixes ·
❌ per-tenant mail config · ❌ parallel testing helpers.

## Roadmap

- Resource syncing (central ↔ tenant copies of users).
- PostgreSQL row-level-security single-database mode (`tenants:rls`), which would make
  single-database tenancy fully automatic.
- Permission-controlled MySQL/PostgreSQL users per tenant.
- Broadcasting channel and search index prefixes; per-tenant mail settings.
- Global queue middleware, if Laravel Rust adds a hook for it, to remove the `tenant_aware` step.
- Storage symlinks for tenant `public` disks.

## Contributing & security

See [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md). Changes are listed in
[CHANGELOG.md](CHANGELOG.md).

## License

MIT — see [LICENSE.md](LICENSE.md). Copyright (c) 2026 Yousef Kadah.
