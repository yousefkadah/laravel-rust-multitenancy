# Configuration reference

Every setting is an environment variable with the same name and default as in the Laravel Go
package. Change any of them in code too:

```rust
Application::configure().with_config(|config, _| {
    config.section_mut::<tenancy::TenancyConfig>().db_prefix = "customer_".into();
});
```

## Typed values and validation

The settings are strings in the environment, but the package reads the ones that pick from a set
into enums, which do the parsing (case-insensitive, `-` and `_` alike):

| Setting | Enum | Accessor |
| --- | --- | --- |
| `TENANCY_IDENTIFICATION` | `IdentificationStrategy` (`manual` → `None`) | `config.identification()?` |
| `TENANCY_BOOTSTRAPPERS` | `BootstrapperKind`, one per entry | `config.bootstrapper_kinds()?`, `config.bootstraps(kind)` |
| `TENANCY_POSTGRES_MODE` | `PostgresMode` | `config.postgres_mode()?` |
| `TENANCY_QUEUE_LIFECYCLE` | `ExecutionMode` | `config.lifecycle_mode()` |
| `TENANCY_*_DATABASE` | `LifecycleStep` | `config.runs(step)` |

The provider calls `TenancyConfig::validate()` at startup, so a typo stops the application with
the setting, the bad value and the valid values:

```text
TENANCY_BOOTSTRAPPERS `cahce` isn't one of: database, cache, filesystem, queue, session, redis, log, url
```

## Shared contract

| Env | Default | Meaning |
| --- | --- | --- |
| `TENANCY_CENTRAL_DOMAINS` | `localhost,127.0.0.1` | comma list of central hosts |
| `TENANCY_BOOTSTRAPPERS` | `database,cache,filesystem,queue` | bootstrappers to run; also `session`, `redis`, `log`, `url` |
| `TENANCY_DB_PREFIX` | `tenant` | tenant database name prefix |
| `TENANCY_DB_SUFFIX` | `` (SQLite: `.sqlite`) | tenant database name suffix |
| `TENANCY_DB_TEMPLATE_CONNECTION` | `` (central) | connection tenant databases copy |
| `TENANCY_POSTGRES_MODE` | `database` | `database` or `schema` |
| `TENANCY_CACHE_PREFIX` | `tenant_%tenant%_` | cache key prefix |
| `TENANCY_FILESYSTEM_SUFFIX` | `tenant%tenant%` | per-tenant directory on scoped disks |
| `TENANCY_HEADER` | `X-Tenant` | request-data header |
| `TENANCY_QUERY_PARAMETER` | `tenant` | request-data query parameter |
| `TENANCY_PATH_PARAMETER` | `tenant` | path route parameter |
| `TENANCY_RESOLVER_CACHE_TTL` | `0` | seconds to cache lookups (0 = off) |
| `TENANCY_CREATE_DATABASE` | `true` | create the database on create |
| `TENANCY_MIGRATE_DATABASE` | `true` | migrate after create |
| `TENANCY_SEED_DATABASE` | `false` | seed after migrate |
| `TENANCY_DELETE_DATABASE` | `true` | drop the database on delete |
| `TENANCY_QUEUE_LIFECYCLE` | `false` | run the create pipeline as a queued job |

## Rust extensions

| Env | Default | Meaning |
| --- | --- | --- |
| `TENANCY_IDENTIFICATION` | `domain_or_subdomain` | `domain`, `subdomain`, `domain_or_subdomain`, `path`, `request_data`, `origin`, `manual` |
| `TENANCY_CENTRAL_CONNECTION` | app default | connection holding `tenants` and `domains` |
| `TENANCY_DB_MAX_CONNECTIONS` | `5` | pool size per tenant connection |
| `TENANCY_DB_MAX_TENANT_CONNECTIONS` | `100` | tenant connections kept registered |
| `TENANCY_SQLITE_DIRECTORY` | central file's directory | where SQLite tenant files go |
| `TENANCY_FILESYSTEM_DISKS` | `local,public` | disks `tenancy::storage` scopes |
| `TENANCY_CACHE_WRAP_DEFAULT` | `true` | wrap the default cache store |
| `TENANCY_IMPERSONATION_TTL` | `60` | impersonation token lifetime (seconds) |
| `TENANCY_RUN_TENANT` | — | set by `tenants:run` in its child processes |
