# Features

Each feature is one file in `src/features/`. Tenant assets is on by default; the others are
functions and `Tenancy` methods you call when you need them.

## Maintenance mode

```shell
laravel tenants:down --tenants=acme --secret=let-me-in
laravel tenants:up --tenants=acme
```

A tenant in maintenance answers `503`. Visiting any page with `?bypass=let-me-in` sets a cookie
that lets you through. In code: `tenancy.down(id, DownOptions { .. })` and `tenancy.up(id)`.

## Pending tenants

```shell
laravel tenants:pending-create --count=10
```

Pending tenants have their databases created and migrated ahead of time. `create` with no ID takes
the oldest one, so sign-ups are instant. A cache lock guarantees two sign-ups never get the same
tenant. `tenants:pending-clear` deletes the pool.

## Tenant assets

`GET /tenancy/assets/{path}` serves a file from the current tenant's `public` disk directory.
`tenancy::features::tenant_asset("logo.png")` builds the URL; `global_asset("app.css")` points at
the shared `public/` directory.

## Impersonation

```rust
// central admin
let token = tenancy::features::impersonate(&tenant, user.id, "/dashboard", None).await?;
let url = tenancy::features::url_on(&request, "acme.example.com", &format!("/impersonate/{}", token.token));

// tenant route
pub async fn impersonate(Params(token): Params<String>, auth: Auth<User>) -> laravel::Result<Redirect> {
    let impersonation = tenancy::features::consume_impersonation(&token).await?;
    let user = User::find_or_fail(impersonation.user_id.parse::<i64>()?).await?;
    auth.login(&user).await?;
    Ok(Redirect::to(impersonation.redirect_url))
}
```

Tokens live in the central `tenant_user_impersonation_tokens` table, work once, and expire after
`TENANCY_IMPERSONATION_TTL` seconds (60).

## Tenant settings

```rust
let sender: String = tenancy::features::setting("mail_from_name", "Acme App".to_owned());
```

Reads the current tenant's `data` with a fallback. (Laravel Rust's configuration can't change per
request, so this replaces stancl's TenantConfig.)

## Universal routes

`tenancy::routes::universal` — pages that work centrally and in tenants.

## Resource syncing

Not yet — see the [roadmap](./roadmap).

## Your own

A feature that registers routes, middleware or drivers at startup implements
`tenancy::features::Feature` and is added with `TenancyServiceProvider::new().feature(MyFeature)`.
See [Architecture & extending](./architecture#a-feature).
