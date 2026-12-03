# Architecture

This document is for contributors and for applications that extend the package. The user guide
is at <https://yousefkadah.github.io/laravel-rust-multitenancy/>; its
[Architecture & extending](docs/guide/architecture.md) page has the same recipes with full
examples.

## Principles

- **One concern per folder, one implementation per file.** A resolver, bootstrapper, database
  manager, lifecycle job, command or feature lives in its own file. Adding one means adding a
  file and registering it, never editing a `match` somewhere else.
- **Traits are the extension points; enums are the keys.** Every extension point is a trait
  object (`Arc<dyn Trait>`) kept in a registry keyed by a fieldless enum. The enums read and write
  the same strings as the `TENANCY_*` settings, so a typo fails at startup with the list of valid
  values.
- **Decorators, not flags.** Caching wraps a resolver or repository (`CachedResolver`,
  `CachedTenantRepository`) instead of being a branch inside it.
- **Scoped, not global.** Bootstrappers never mutate global state for a tenant. They describe
  their effect on a `TenantScope`, and `Tenancy` applies it to exactly the tenant's future, so
  concurrent tenants on one runtime never see each other's connection, cache prefix or context.
- **One error type.** Every failure the package defines is a `TenancyError` variant with an HTTP
  status. Callers match on variants, not strings.
- **The contract is shared with Laravel Go.** Table and column names, `TENANCY_*` settings,
  command names and flags, event names and the context key are identical in
  [laravel-go-multitenancy](https://github.com/yousefkadah/laravel-go-multitenancy), so a central
  database can be shared. Changing any of them is a breaking change in both packages.

## Folder map

| Rust module | Go package | What lives there | Extension point | Keyed by |
| --- | --- | --- | --- | --- |
| `src/tenant/` | `tenant` | `Tenant`, `Domain`, ID validation, the repository, the per-task tenant context | `TenantRepository`, `IdGenerator` | — |
| `src/identification/` | `identification` | Strategies, one resolver per file, the cached-resolver decorator, middleware, route guards, the not-found handler | `Resolver`, `TenantNotFoundHandler` | `IdentificationStrategy` |
| `src/bootstrappers/` | `bootstrapper` | One bootstrapper per file, `TenantScope`, the registry | `Bootstrapper` | `BootstrapperKind` |
| `src/database/` | `database` | `TenantDatabase`, one manager per driver, connection pooling | `DatabaseManager` | `DatabaseDriver` (+ `PostgresMode`) |
| `src/lifecycle/` | `lifecycle` | Pipelines, one job per file, execution mode | `LifecycleJob` | `LifecycleStep` |
| `src/events/` | `events` | Event structs by subject: tenant, domain, database, tenancy | — | — |
| `src/single_db/` | `singledb` | `BelongsToTenant` and automatic query scoping | `BelongsToTenant` | — |
| `src/commands/` | `commands.go` | One console command per file | — | — |
| `src/features/` | `features` | One optional feature per file | `Feature` | — |
| `src/testing/` | `tenancytest` | Test helpers, behind the `testing` Cargo feature | — | — |
| `src/support/` | `internal` | Private helpers: `string_enum!`, `TtlCache`, host parsing | — | — |
| `src/config.rs` | `config.go` | `TenancyConfig`, read from `TENANCY_*`, with typed accessors | — | — |
| `src/error.rs` | `tenant/errors.go` | `TenancyError` | — | — |
| `src/tenancy.rs` | `tenancy.go` | The `Tenancy` facade that every entry point goes through | — | — |
| `src/provider.rs` | `package.go` | `TenancyServiceProvider`, which builds the registries and wires everything | — | — |
| `src/lib.rs` | `doc.go` | Re-exports and `prelude` | — | — |

Names follow each language's conventions (`single_db` and `singledb`, `testing` and
`tenancytest`), but the concerns and the files inside them line up one to one.

`tests/` is split the same way: `identification.rs`, `isolation.rs`, `lifecycle.rs`,
`commands.rs`, `features.rs`, `single_db.rs`, plus `integration_postgres_mysql.rs` for real
servers. Shared setup is in `tests/common/mod.rs`. `commands_tenants_run.rs` is a separate binary
because `tenants:run` sets a process environment variable.

## Request flow

```text
request
  │
  ▼
IdentifyTenant (global middleware, src/identification/middleware.rs)
  │  strategy = TENANCY_IDENTIFICATION        ── manual → no global middleware
  │  resolver = registry[strategy]            ── wrapped in CachedResolver when TTL > 0
  │  identifier(request) ── None ─────────────► central request: handler runs as is
  │  resolve(identifier) ── None / pending ───► TenantNotFoundHandler (404 by default)
  ▼
initialize (maintenance check → 503 unless bypassed)
  │
  ▼
Tenancy::scoped(tenant, handler)           (src/tenancy.rs)
  │  dispatch InitializingTenancy
  │  for each enabled Bootstrapper: bootstrap(&mut TenantScope)
  │      └─ on error: revert the ones that ran, return the error
  │  apply the scope: use_connection, propagate_to_queue, instrument(span), keep(guard)
  │  set the tenant on the task-local context and the Laravel context
  │  dispatch TenancyInitialized
  ▼
handler runs as the tenant (models, cache, storage, queue, logs are tenant-scoped)
  │
  ▼
end
  │  dispatch EndingTenancy
  │  revert every bootstrapper (errors are reported, not returned)
  │  restore the previous context, drop the scope's guards
  │  dispatch TenancyEnded
  ▼
response
```

`Tenancy::run`, `run_by_id` and `run_for_each`, the `tenants:*` commands and queued jobs take
the same path from `Tenancy::scoped` down. `Tenancy::central` is its mirror: no tenant, central
connection.

## Lifecycle flow

```text
Tenancy::create(NewTenant)
  ├─ validate the ID and domains, insert the row and domains
  │    → TenantCreating, TenantCreated, DomainCreated
  └─ create pipeline (inline, or queued when TENANCY_QUEUE_LIFECYCLE=true)
       CreateDatabase → MigrateDatabase → SeedDatabase → on_create jobs…
       └─ inline, on error: the tenant is removed again and the error returned

Tenancy::delete(id)
  └─ delete pipeline: DeleteDatabase → DeleteDomains → on_delete jobs…
       └─ then the row is removed       → TenantDeleting, DomainDeleted, TenantDeleted
```

Each job's `should_run` reads its `TENANCY_*_DATABASE` switch through
`TenancyConfig::runs(LifecycleStep)`.

## Extending

Every recipe is one file plus one line of registration. Inside the crate, the registration is in
the folder's `mod.rs` and the registry's `with_defaults`; in an application, it is a call on
`TenancyServiceProvider`.

| To add | Implement | In the crate | In an application |
| --- | --- | --- | --- |
| A way to identify tenants | `Resolver` | `src/identification/<name>.rs`, a variant in `IdentificationStrategy`, an entry in `ResolverRegistry::with_defaults` | `.resolver(IdentificationStrategy::X, MyResolver)` |
| A response for unknown tenants | `TenantNotFoundHandler` (or a closure) | — | `.on_tenant_not_found(handler)` |
| Something that changes per tenant | `Bootstrapper` | `src/bootstrappers/<name>.rs`, a variant in `BootstrapperKind`, an entry in `BootstrapperRegistry::with_defaults` | `.bootstrapper(B)`, or `.bootstrapper_for(BootstrapperKind::X, B)` to replace one |
| A database driver | `DatabaseManager` | `src/database/<driver>.rs`, a variant in `DatabaseDriver`, an entry in `DatabaseManagerRegistry::with_defaults` | `.database_manager(DatabaseDriver::X, M)` |
| A step when tenants are created or deleted | `LifecycleJob` | `src/lifecycle/<step>.rs`, a variant in `LifecycleStep`, a push in `Pipeline::create` or `Pipeline::delete` | `.on_create(Job)` / `.on_delete(Job)` |
| An optional feature | `Feature` (when it registers routes or middleware) | `src/features/<name>.rs`, a row in the module table | `.feature(F)` |
| A console command | `#[command("tenants:x")]` function | `src/commands/<name>.rs`, `mod <name>;` and a row in `src/commands/mod.rs` | An ordinary command taking `Inject<Tenancy>` |
| Another tenant store | `TenantRepository` | — | `.repository(\|central\| MyRepository::new(central))` |
| Tenant IDs | `IdGenerator` (or a closure) | — | `.id_generator(\|\| uuid::Uuid::new_v4().to_string())` |

## Conventions

- New enums use `support::string_enum!`, which gives `ALL`, `as_str`, `Display`, `FromStr`
  (case-insensitive, `-` and `_` alike, aliases) and serde. Enums that will grow are
  `#[non_exhaustive]`.
- Async trait methods return `BoxFuture<'a, laravel::Result<T>>`, so the traits stay object-safe.
- Names that reach SQL go through `tenant::validate_id` or `database::validate_database_name`,
  and identifiers are quoted with `DatabaseDriver::quote`. Nothing unvalidated is interpolated
  into DDL.
- Every public item has a doc comment; fallible functions have an `# Errors` section. CI runs
  `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings` and
  `RUSTDOCFLAGS=-D warnings cargo doc`.
- A behaviour change comes with a test in the `tests/` file for its concern.
