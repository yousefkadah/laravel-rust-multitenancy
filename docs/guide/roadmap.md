# Roadmap & changelog

## Roadmap

- Resource syncing (central ↔ tenant copies of records such as users).
- PostgreSQL row-level security for single-database tenancy (`tenants:rls`).
- A separate database user per tenant (MySQL/PostgreSQL).
- Broadcasting channel and search index prefixes; per-tenant mail settings.
- Global queue middleware, if Laravel Rust gains a hook for it.
- Symlinks for tenant `public` disks.

## 0.1.0 — 2026-12-03

First release, for Laravel Rust 0.1.4: tenants and domains, six identification modes, database /
cache / filesystem / queue / session / redis / log / url bootstrappers, SQLite / PostgreSQL / MySQL
/ MariaDB managers, the lifecycle and every shared event, all `tenants:*` commands, maintenance
mode, pending tenants, tenant assets, impersonation tokens, single-database helpers and testing
helpers. Every part is a trait with an enum-keyed registry: see
[Architecture & extending](./architecture).

See [CHANGELOG.md](https://github.com/yousefkadah/laravel-rust-multitenancy/blob/main/CHANGELOG.md).
