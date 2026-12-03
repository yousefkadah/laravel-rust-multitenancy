# Installation

```shell
cargo add laravel-rust-multitenancy --features postgres   # or sqlite, mysql
```

The library is named `tenancy`. Register the provider in `src/app.rs`:

```rust
use laravel::Application;

Application::configure()
    .with_providers(|providers| {
        providers.add(
            tenancy::TenancyServiceProvider::new()
                .tenant_migrations(laravel::db::migrations!("database/migrations/tenant"))
                .tenant_seeder(database::seeders::tenant), // optional
        );
    })
```

Create the tenant migrations directory and the central tables:

```shell
laravel tenancy:install
laravel migrate
```

`migrate` creates `tenants`, `domains` and `tenant_user_impersonation_tokens` on the central
connection. It never runs tenant migrations; `tenants:migrate` does.

Tell Cargo to rebuild when tenant migrations change, in `build.rs`:

```rust
fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
    println!("cargo::rerun-if-changed=database/migrations/tenant");
}
```

## Production checklist

- Add tenant domains (or a wildcard) to Laravel's **trusted hosts**: Laravel only answers the
  `APP_URL` host and its subdomains in production.
- Set `TENANCY_CENTRAL_DOMAINS` to your central hosts, such as `example.com,www.example.com`.
- Keep queue workers on the central connection (the package pins the framework's own tables to it
  for you).
