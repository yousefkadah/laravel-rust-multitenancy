# Comparison with stancl/tenancy

[stancl/tenancy](https://tenancyforlaravel.com) is the reference multi-tenancy package for Laravel
PHP. This package borrows its concepts (no code) and maps them onto Laravel Rust.

| stancl/tenancy | Here |
| --- | --- |
| `Tenant` / `Domain` models, `data` column | `Tenant` / `Domain`, same tables shared with the Go package |
| `tenancy()->initialize()` / `end()` | `tenancy.run(&tenant, future)` — scoped, can't leak |
| `tenancy()->central(fn)` / `runForMultiple` | `central(future)` / `run_for_each` |
| Identification middleware (domain, subdomain, path, request data) | same, plus `Origin`; global by default |
| `PreventAccessFromCentralDomains`, `PreventAccessFromUnwantedDomains` | same names |
| DatabaseTenancyBootstrapper | `database` bootstrapper (`db::using_connection`) |
| CacheTenancyBootstrapper | wrapped default cache store with prefix |
| FilesystemTenancyBootstrapper | `tenancy::storage` (⚠️ import swap) |
| QueueTenancyBootstrapper | context propagation + `tenant_aware` (⚠️ one line) |
| RedisTenancyBootstrapper | `redis` bootstrapper + `bootstrappers::redis::key` (⚠️ wrap keys) |
| UrlTenancyBootstrapper | `url` bootstrapper + `bootstrappers::url::to` (⚠️ helper) |
| `TenancyBootstrapper` interface | `Bootstrapper` trait, registered by `BootstrapperKind` |
| Tenant resolvers, `CachedTenantResolver` | `Resolver` trait per `IdentificationStrategy`, `CachedResolver` |
| `$onFail` on identification middleware | `on_tenant_not_found` handler |
| Database managers | `DatabaseManager` per `DatabaseDriver`: SQLite, PostgreSQL (database / schema), MySQL, MariaDB |
| Job pipelines on `TenantCreated` / `TenantDeleted` | `LifecycleJob` pipelines, sync or queued, extended with `on_create` / `on_delete` |
| Custom tenant model | `TenantRepository` trait, `CachedTenantRepository` |
| `tenants:migrate`, `tenants:run`, `tenants:seed`, … | same names |
| `BelongsToTenant` global scope | `BelongsToTenant` trait + hooks + `.scope()` (⚠️ no global scopes in Laravel Rust) |
| User impersonation | tokens ✅, login in your handler ⚠️ |
| TenantConfig | `features::setting` ⚠️ |
| Maintenance mode, pending tenants, universal routes, tenant assets | ✅ |
| Resource syncing | ❌ roadmap |
| PostgreSQL RLS | ❌ roadmap |
