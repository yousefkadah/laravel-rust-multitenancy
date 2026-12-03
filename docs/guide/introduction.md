# Introduction

**laravel-rust-multitenancy** makes a [Laravel Rust](https://crates.io/crates/laravel-rust) application
multi-tenant: one deployment serves many customers ("tenants"), each with its own data.

The package's first rule is that **your application code shouldn't care about tenancy**. Once the
provider is installed and routes are split into central and tenant routes, ordinary code is
tenant-scoped automatically:

- models, the query builder and `db::query!` use the tenant's database,
- the default cache store prefixes every key with the tenant,
- sessions are pinned to their tenant,
- log lines carry `tenant=<id>`,
- jobs, listeners, notifications and workflows dispatched in a tenant carry it to the worker,
- `tenants:run` runs any console command once per tenant.

Where Laravel Rust makes something impossible to automate, the package gives you the smallest
possible manual step and says so honestly — see [What's automatic](./automatic).

## Two kinds of tenancy

- **Multi-database** (default): each tenant gets its own SQLite file, PostgreSQL database or
  schema, or MySQL/MariaDB database. Isolation is enforced by the database itself.
- **Single-database**: tenants share tables, told apart by a `tenant_id` column. See
  [Single-database tenancy](./single-database).

## Status

Version 0.1.0 targets Laravel Rust 0.1.4, which is in beta. Expect breaking changes until 1.0.

::: info Not an official Laravel package
This is a community project, not affiliated with or endorsed by Laravel. Its design borrows
concepts from [stancl/tenancy](https://tenancyforlaravel.com) — see the [comparison](./comparison).
:::
