# Changelog

All notable changes to this package are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the package follows
[Semantic Versioning](https://semver.org/) (pre-1.0: minor versions may break).

## [0.1.0] - 2026-12-03

First release, for Laravel Rust 0.1.4.

### Added

- Central `tenants` and `domains` tables (shared with laravel-go-multitenancy) and the
  `tenant_user_impersonation_tokens` table.
- `Tenancy` service: find, create (with the pending pool), update and delete tenants and domains;
  `run`, `run_by_id`, `run_for_each` and `central`.
- Identification by domain, subdomain, domain-or-subdomain, path, request data and `Origin`, as
  global middleware by default; route helpers `routes::central`, `tenant`, `tenant_path`,
  `universal`.
- Bootstrappers, switched on by `BootstrapperKind`: database (SQLite files, PostgreSQL databases
  or schemas, MySQL/MariaDB databases), cache (wrapped default store), filesystem
  (`tenancy::storage`), queue (context propagation and `tenant_aware` job middleware), session
  (database sessions in the tenant database), redis (`redis::key`), log (`tracing` span) and url
  (`url::to`).
- Lifecycle pipelines with every shared event, sync or queued; tenant migrations and seeders.
- Extension points, each a trait with an enum-keyed registry: `Resolver` (by
  `IdentificationStrategy`, with the `CachedResolver` decorator), `TenantNotFoundHandler`,
  `Bootstrapper` (by `BootstrapperKind`), `DatabaseManager` (by `DatabaseDriver`),
  `LifecycleJob` (`on_create`, `on_delete`), `Feature`, `TenantRepository` (with the
  `CachedTenantRepository` decorator) and `IdGenerator`.
- `TenancyError` for every failure, with an HTTP status; settings validated at startup.
- `tenancy::prelude`, `ARCHITECTURE.md` and an "Architecture & extending" guide.
- Commands: `tenancy:install`, `tenants:list`, `create`, `delete`, `migrate`, `migrate-fresh`,
  `rollback`, `seed`, `run`, `down`, `up`, `pending-create`, `pending-clear`, `domains`.
- Maintenance mode, pending tenants, tenant assets, impersonation tokens, tenant settings,
  single-database helpers, and testing helpers behind the `testing` feature.
- Documentation site (VitePress).

[0.1.0]: https://github.com/yousefkadah/laravel-rust-multitenancy/releases/tag/v0.1.0
