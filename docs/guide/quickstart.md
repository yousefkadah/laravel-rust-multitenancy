# Quickstart

## 1. Split your routes

```rust
// src/routes/web.rs
use laravel::prelude::*;

pub fn routes(route: &mut Router) {
    tenancy::routes::central(route, |route| {
        route.get("/", pages::welcome);
        route.post("/register", tenants::store);
    });

    tenancy::routes::tenant(route, |route| {
        route.get("/", dashboard::show);
        route.get("/posts", posts::index);
    });
}
```

Central routes answer on the first central domain (`localhost` by default) and refuse tenants.
Tenant routes refuse central requests.

## 2. Write a tenant migration

```rust
// database/migrations/tenant/2026_12_03_000001_create_posts_table.rs
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("posts", |table| {
            table.id();
            table.string("title");
            table.timestamps();
        })
        .await
}
```

## 3. Write tenant-agnostic handlers

```rust
pub async fn index() -> laravel::Result<Json<Vec<Post>>> {
    Ok(Json(Post::query().get().await?))
}
```

Nothing here mentions a tenant: the request on `acme.localhost` already runs on acme's database.

## 4. Create tenants

```shell
laravel tenants:create acme --domain=acme.localhost
laravel tenants:create beta --domain=beta            # a subdomain of every central domain
```

Or from a sign-up handler:

```rust
pub async fn store(tenancy: Inject<Tenancy>, Valid(form): Valid<SignUp>) -> laravel::Result<Redirect> {
    let tenant = tenancy
        .create(NewTenant::with_id(&form.slug).domain(&form.slug).set("plan", "trial"))
        .await?;
    Ok(Redirect::to(format!("http://{}.localhost:8000/", tenant.id)))
}
```

Visit `http://acme.localhost:8000/posts` and `http://beta.localhost:8000/posts`: each sees only its
own posts.
