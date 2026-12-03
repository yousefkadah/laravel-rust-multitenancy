---
layout: home

hero:
  name: Laravel Rust Multitenancy
  text: Automatic multi-tenancy for Laravel Rust
  tagline: Install one provider, split your routes — your models, queries, cache, sessions and logs follow the tenant with no code changes. Community package, not affiliated with or endorsed by Laravel.
  image:
    src: /logo.svg
    alt: rust-multitenancy
  actions:
    - theme: brand
      text: Get started
      link: /guide/introduction
    - theme: alt
      text: GitHub
      link: https://github.com/yousefkadah/laravel-rust-multitenancy

features:
  - title: Your code stays tenant-agnostic
    details: Inside a tenant request the tenant's connection is the default one, so models, the query builder and db::query! need no tenant IDs.
  - title: Every way to find a tenant
    details: Domains, subdomains, paths, headers, query parameters and the Origin header — identified before the session starts.
  - title: Database per tenant, or shared
    details: SQLite files, PostgreSQL databases or schemas, MySQL and MariaDB databases — or one shared database with BelongsToTenant.
  - title: Cache, sessions, logs, queues
    details: The default cache store is prefixed per tenant, sessions are pinned, logs carry the tenant, queued work knows its tenant.
  - title: Operations built in
    details: tenants:migrate --parallel, tenants:run for any command, maintenance mode, a pending tenant pool, impersonation tokens.
  - title: One design, two languages
    details: Same schema, settings, commands and events as the Laravel Go package, so Rust and Go services can share one tenant registry.
---

## A tenant app in a few lines

```rust
// src/app.rs
providers.add(
    tenancy::TenancyServiceProvider::new()
        .tenant_migrations(laravel::db::migrations!("database/migrations/tenant")),
);

// src/routes/web.rs
tenancy::routes::central(route, |route| {
    route.get("/", pages::welcome);
});
tenancy::routes::tenant(route, |route| {
    route.get("/posts", posts::index); // Post::query() reads the tenant's own database
});
```

```shell
laravel tenants:create acme --domain=acme.localhost
```

::: tip Also available for Laravel Go
The same package, with the same schema, settings and commands, exists for Laravel Go:
[laravel-go-multitenancy](https://yousefkadah.github.io/laravel-go-multitenancy/).
:::

::: warning Community package
This project is not affiliated with or endorsed by Laravel. It's inspired by the concepts of
stancl/tenancy for PHP and written from scratch for Laravel Rust, which is in beta.
:::
