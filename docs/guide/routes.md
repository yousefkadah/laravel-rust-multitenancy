# Routes: central vs tenant

```rust
pub fn routes(route: &mut Router) {
    tenancy::routes::central(route, |route| { /* landing page, sign-up, admin */ });
    tenancy::routes::tenant(route, |route| { /* the tenant app */ });
    tenancy::routes::universal(route, |route| { /* pages for both */ });
}
```

- **`central`** registers its routes on the first central domain and adds `CentralDomainsOnly`.
  Because Laravel Rust gives routes with a domain precedence, a central `/` and a tenant `/` can
  coexist. Use `central_on(route, "admin.example.com", ..)` for another central host.
- **`tenant`** adds `PreventAccessFromCentralDomains`; identification already happened globally.
  With `TENANCY_IDENTIFICATION=path` it behaves like `tenant_path`.
- **`tenant_path`** prefixes the group with `/{tenant}` and identifies by it. Handlers that take path
  parameters receive the tenant ID first.
- **`universal`** routes work in both; `tenancy::current()` tells which.

::: warning Shared hosts
With `path`, `request_data` or `origin` identification, central and tenant routes live on the same
host, so a central route and a tenant route can't have the same method and path.
:::

Linking works as usual: `route!(posts::index)` builds a URL on the current request's host, so a
link rendered for `acme.com` stays on `acme.com`.
