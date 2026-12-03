# Architecture & extending

The package is built from a handful of small parts, each in its own folder, each behind a trait.
Everything the package does by default is one implementation of one of those traits, registered
under an enum key. To change a behaviour, you register your own implementation under the same
key; to add one, you register it next to the others. Nothing needs forking.

This page is for applications that extend the package. Contributors will also want
[`ARCHITECTURE.md`](https://github.com/yousefkadah/laravel-rust-multitenancy/blob/main/ARCHITECTURE.md),
which covers conventions and how to add a built-in.

## The folders

| Module | What lives there | Extension point | Keyed by |
| --- | --- | --- | --- |
| `tenancy::tenant` | `Tenant`, `Domain`, the tenant store, the current-tenant context | `TenantRepository`, `IdGenerator` | — |
| `tenancy::identification` | Strategies, one resolver each, middleware, route guards | `Resolver`, `TenantNotFoundHandler` | `IdentificationStrategy` |
| `tenancy::bootstrappers` | One bootstrapper per kind, `TenantScope` | `Bootstrapper` | `BootstrapperKind` |
| `tenancy::database` | Tenant databases, one manager per driver | `DatabaseManager` | `DatabaseDriver` |
| `tenancy::lifecycle` | The create and delete pipelines, one job per step | `LifecycleJob` | `LifecycleStep` |
| `tenancy::features` | Optional features, one per file | `Feature` | — |
| `tenancy::events` | Event structs | — | — |
| `tenancy::single_db` | `BelongsToTenant` | `BelongsToTenant` | — |
| `tenancy::commands` | The `tenancy:*` and `tenants:*` commands | — | — |
| `tenancy::testing` | Test helpers, behind the `testing` Cargo feature | — | — |

The [Laravel Go version](https://yousefkadah.github.io/laravel-go-multitenancy/) has the same
folders under Go names (`bootstrapper`, `singledb`, `tenancytest`).

Every enum reads and writes the same strings as the `TENANCY_*` settings
(`IdentificationStrategy::Subdomain` is `subdomain`, `BootstrapperKind::Cache` is `cache`), and a
setting that names an unknown value stops the application at startup with the valid values
listed.

`use tenancy::prelude::*;` brings in the everyday types and every extension trait.

## What happens on a request

```text
request
  → IdentifyTenant            resolver for TENANCY_IDENTIFICATION: identifier(), then resolve()
      no identifier           → central request, handler runs as is
      unknown or pending      → TenantNotFoundHandler (404 by default)
  → maintenance check         503 unless the bypass cookie is set
  → bootstrappers             each enabled one's bootstrap(&mut TenantScope), in order
  → your handler              runs as the tenant
  → end                       every bootstrapper's revert(), the context is restored
response
```

`Tenancy::run`, `tenants:*` commands and queued jobs take the same path from the bootstrappers
on. Events fire along the way: `InitializingTenancy`, `TenancyInitialized`, `EndingTenancy`,
`TenancyEnded`.

## Extension points

| To change or add | Implement | Register with |
| --- | --- | --- |
| How a request names its tenant | `Resolver` | `.resolver(IdentificationStrategy::X, r)` |
| What unknown tenants get | `TenantNotFoundHandler`, or a closure | `.on_tenant_not_found(h)` |
| What changes while a tenant is active | `Bootstrapper` | `.bootstrapper(b)`, or `.bootstrapper_for(BootstrapperKind::X, b)` to replace one |
| How tenant databases are made | `DatabaseManager` | `.database_manager(DatabaseDriver::X, m)` |
| What happens when tenants are created or deleted | `LifecycleJob` | `.on_create(job)`, `.on_delete(job)` |
| Routes or middleware of an optional feature | `Feature` | `.feature(f)` |
| Where tenants are stored | `TenantRepository` | `.repository(\|central\| r)` |
| How tenant IDs are made | `IdGenerator`, or a closure | `.id_generator(g)` |

All of them are methods on `TenancyServiceProvider`, chained where you install it:

```rust
fn provider() -> TenancyServiceProvider {
    TenancyServiceProvider::new()
        .tenant_migrations(laravel::db::migrations!("database/migrations/tenant"))
        .resolver(IdentificationStrategy::RequestData, ApiKeyResolver)
        .bootstrapper(ActiveTenants::default())
        .on_create(CreateStripeCustomer)
        .feature(Robots)
}
```

The recipes below each end with their registration line.

## A resolver

A resolver works in two steps. `identifier` reads what the request names, without touching the
database; `resolve` looks it up. Splitting them lets the package cache lookups by identifier for
any resolver: set `TENANCY_RESOLVER_CACHE_TTL` to a number of seconds and every resolver is
wrapped in a `CachedResolver`, which is flushed whenever tenants or domains change.

This one identifies tenants by an API key header, in place of the built-in request-data resolver:

```rust
use futures_util::future::BoxFuture;
use laravel::http::Request;
use tenancy::prelude::*;
use tenancy::TenancyConfig;

struct ApiKeyResolver;

impl Resolver for ApiKeyResolver {
    fn identifier(&self, request: &Request, _config: &TenancyConfig) -> Option<String> {
        request.header("x-api-key").map(str::to_owned)
    }

    fn resolve<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        key: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        Box::pin(async move {
            let tenants = tenancy.all().await?;
            Ok(tenants.into_iter().find(|tenant| tenant.get_str("api_key") == Some(key)))
        })
    }
}

fn provider() -> TenancyServiceProvider {
    TenancyServiceProvider::new().resolver(IdentificationStrategy::RequestData, ApiKeyResolver)
}
```

With `TENANCY_IDENTIFICATION=request_data`, every request is identified with it; so are routes
behind the `InitializeTenancyByRequestData` middleware.

## A not-found handler

The default answers `404` with the `TenancyError`. A closure can answer anything else:

```rust
use laravel::http::{IntoResponse, Redirect, Request};
use tenancy::prelude::*;

fn provider() -> TenancyServiceProvider {
    TenancyServiceProvider::new().on_tenant_not_found(
        |_error: TenancyError, _request: Request| async {
            Ok(Redirect::to("https://example.com/?unknown-workspace").into_response())
        },
    )
}
```

## A bootstrapper

A bootstrapper prepares the application for a tenant and undoes it afterwards. It never changes
global state for the tenant: it describes the change on the `TenantScope` it gets, and the
package applies it to exactly the tenant's code. That's what keeps two tenants served at the same
time on one runtime apart.

| `TenantScope` method | Effect for the tenant's code |
| --- | --- |
| `tenant()` | The tenant being bootstrapped |
| `use_connection(name)` | `name` is the default database connection |
| `propagate_to_queue()` | Jobs, listeners and workflows it dispatches carry the tenant |
| `instrument(span)` | Runs inside the `tracing` span |
| `keep(guard)` | `guard` lives until the code finishes, then is dropped |

This one counts the tenants being served right now:

```rust
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use futures_util::future::BoxFuture;
use tenancy::prelude::*;

#[derive(Default)]
struct ActiveTenants(Arc<AtomicUsize>);

struct Leave(Arc<AtomicUsize>);

impl Drop for Leave {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Bootstrapper for ActiveTenants {
    fn name(&self) -> &'static str {
        "active_tenants"
    }

    fn bootstrap<'a>(&'a self, scope: &'a mut TenantScope) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            self.0.fetch_add(1, Ordering::Relaxed);
            scope.keep(Leave(Arc::clone(&self.0)));
            Ok(())
        })
    }
}

fn provider() -> TenancyServiceProvider {
    TenancyServiceProvider::new().bootstrapper(ActiveTenants::default())
}
```

Your own bootstrappers always run, after the built-in ones that `TENANCY_BOOTSTRAPPERS` enables.
To replace a built-in one, register yours under its kind; it then runs when that kind is enabled.
This `log` bootstrapper adds the tenant's plan to the span:

```rust
use futures_util::future::BoxFuture;
use tenancy::prelude::*;

struct LogWithPlan;

impl Bootstrapper for LogWithPlan {
    fn name(&self) -> &'static str {
        "log"
    }

    fn bootstrap<'a>(&'a self, scope: &'a mut TenantScope) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let tenant = scope.tenant();
            let span = tracing::info_span!(
                "tenant",
                tenant = %tenant.id,
                plan = tenant.get_str("plan").unwrap_or("free"),
            );
            scope.instrument(span);
            Ok(())
        })
    }
}

fn provider() -> TenancyServiceProvider {
    TenancyServiceProvider::new().bootstrapper_for(BootstrapperKind::Log, LogWithPlan)
}
```

Bootstrappers can also hook into startup: `configure` may change the application's
configuration, and `register` may add middleware, drivers or routes. Both do nothing by default.

## A database manager

The template connection's driver picks the manager. `prepare` turns a copy of the template
connection into the tenant's; `exists`, `create` and `delete` manage the database on the server.
A manager that only changes one of them can delegate the rest to the built-in one. This one
creates MySQL databases with another collation:

```rust
use futures_util::future::BoxFuture;
use tenancy::database::{MySqlDatabaseManager, TenantDatabase};
use tenancy::prelude::*;
use tenancy::TenancyConfig;

struct MySqlAccentSensitive(MySqlDatabaseManager);

impl DatabaseManager for MySqlAccentSensitive {
    fn prepare(
        &self,
        database: &mut TenantDatabase,
        tenant: &Tenant,
        config: &TenancyConfig,
    ) -> laravel::Result<()> {
        self.0.prepare(database, tenant, config)
    }

    fn exists<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<bool>> {
        self.0.exists(database)
    }

    fn create<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<()>> {
        // `database.name` was validated when it was planned; quote it all the same.
        Box::pin(database.admin_statement(format!(
            "CREATE DATABASE {} CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_cs",
            DatabaseDriver::MySql.quote(&database.name)
        )))
    }

    fn delete<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<()>> {
        self.0.delete(database)
    }
}

fn provider() -> TenancyServiceProvider {
    TenancyServiceProvider::new().database_manager(
        DatabaseDriver::MySql,
        MySqlAccentSensitive(MySqlDatabaseManager::default()),
    )
}
```

Only put names into SQL that went through `tenancy::database::validate_database_name`, and quote
them with `DatabaseDriver::quote`. Database names that `TenantDatabase::plan` returns already
passed validation.

## A lifecycle job

Creating a tenant runs the create pipeline, `create_database → migrate_database → seed_database`,
then your `on_create` jobs. Deleting one runs `delete_database → delete_domains`, then your
`on_delete` jobs, before the tenant's row is removed. A failing create job removes the tenant
again.

```rust
use futures_util::future::BoxFuture;
use tenancy::prelude::*;
use tenancy::TenancyConfig;

struct CreateStripeCustomer;

impl LifecycleJob for CreateStripeCustomer {
    fn name(&self) -> &'static str {
        "create_stripe_customer"
    }

    /// Only for paying tenants.
    fn should_run(&self, tenant: &Tenant, _config: &TenancyConfig) -> bool {
        tenant.get_str("plan").is_some_and(|plan| plan != "free")
    }

    fn run<'a>(&'a self, tenancy: &'a Tenancy, tenant: &'a Tenant) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let mut tenant = tenant.clone();
            tenant.set("stripe_customer", "cus_123");
            tenancy.update(&tenant).await.map(|_| ())
        })
    }
}

fn provider() -> TenancyServiceProvider {
    TenancyServiceProvider::new().on_create(CreateStripeCustomer)
}
```

With `TENANCY_QUEUE_LIFECYCLE=true` the whole create pipeline, your jobs included, runs on the
queue.

## A feature

A feature that needs routes, middleware or drivers implements `Feature`, whose `register` runs
once at startup:

```rust
use laravel::container::Registrar;
use tenancy::prelude::*;
use tenancy::TenancyConfig;

/// A `robots.txt` per tenant, from its `robots` setting.
struct Robots;

impl Feature for Robots {
    fn name(&self) -> &'static str {
        "robots"
    }

    fn register(&self, app: &mut Registrar, _config: &TenancyConfig) {
        app.routing().web(|route| {
            route.get("/robots.txt", async || {
                tenancy::features::setting("robots", "User-agent: *".to_owned())
            });
        });
    }
}

fn provider() -> TenancyServiceProvider {
    TenancyServiceProvider::new().feature(Robots)
}
```

## A command

Your own commands are ordinary Laravel Rust commands. Take `Inject<Tenancy>` and use
`run_for_each` to do something in every tenant, each run as that tenant:

```rust
use laravel::console::{Console, command};
use laravel::container::Inject;
use tenancy::Tenancy;

/// Count every tenant's notes.
#[command("notes:count")]
pub async fn count_notes(console: &mut Console, tenancy: Inject<Tenancy>) -> laravel::Result<()> {
    let results = tenancy
        .run_for_each(&[], |_tenant| async {
            laravel::db::query!("SELECT COUNT(*) FROM notes").scalar::<i64>().await
        })
        .await?;
    for (tenant, count) in results {
        match count {
            Ok(count) => console.success(format!("{}: {} notes", tenant.id, count.unwrap_or(0))),
            Err(error) => console.error(format!("{}: {error}", tenant.id)),
        }
    }
    Ok(())
}
```

## The tenant store and IDs

By default tenants live in the central database's `tenants` and `domains` tables. A repository of
your own replaces that store; wrap it in `CachedTenantRepository` to remember lookups. IDs of
tenants created without one come from an `IdGenerator`; a closure is one:

```rust
use std::time::Duration;

use tenancy::prelude::*;
use tenancy::tenant::{CachedTenantRepository, DatabaseTenantRepository};

fn provider() -> TenancyServiceProvider {
    TenancyServiceProvider::new()
        .repository(|central| {
            CachedTenantRepository::new(DatabaseTenantRepository::new(central), Duration::from_secs(30))
        })
        .id_generator(|| uuid::Uuid::new_v4().simple().to_string())
}
```

The cache is per process: with several processes, keep the TTL short.
