//! Identification by request data, the Origin header and the path.

mod common;

use laravel::prelude::*;
use laravel::testing::prelude::*;

fn shared_host_routes(route: &mut Router) {
    tenancy::routes::central(route, |route| {
        route.get("/home", async || "central home");
    });
    tenancy::routes::tenant(route, |route| {
        route.get("/dashboard", async || {
            format!("tenant {}", tenancy::current_id().unwrap_or_default())
        });
    });
    tenancy::routes::universal(route, |route| {
        route.get("/whoami", async || {
            tenancy::current_id().unwrap_or_else(|| "central".to_owned())
        });
    });
}

fn path_routes(route: &mut Router) {
    tenancy::routes::tenant_path(route, |route| {
        route.get("/dashboard", async || {
            format!("tenant {}", tenancy::current_id().unwrap_or_default())
        });
    });
    route.get("/", async || "central home");
}

async fn with_tenant(app: &Application) {
    common::migrate(app).await;
    common::create_tenant(app, "acme", "acme.localhost").await;
}

#[laravel::test]
async fn request_data_reads_the_header_then_the_query() {
    let dir = common::directory();
    let app = common::configure_with(&dir, shared_host_routes)
        .with_envs([("TENANCY_IDENTIFICATION", "request_data")])
        .create();
    with_tenant(&app).await;

    app.get("/dashboard")
        .header("X-Tenant", "acme")
        .await
        .assert_ok()
        .assert_see("tenant acme");
    app.get("/dashboard?tenant=acme")
        .await
        .assert_ok()
        .assert_see("tenant acme");
    app.get("/dashboard").await.assert_status(404);
    app.get("/dashboard")
        .header("X-Tenant", "nobody")
        .await
        .assert_status(404);
    app.get("/home")
        .await
        .assert_ok()
        .assert_see("central home");
    app.get("/home")
        .header("X-Tenant", "acme")
        .await
        .assert_status(404);
}

#[laravel::test]
async fn origin_reads_the_origin_header() {
    let dir = common::directory();
    let app = common::configure_with(&dir, shared_host_routes)
        .with_envs([("TENANCY_IDENTIFICATION", "origin")])
        .create();
    with_tenant(&app).await;

    app.get("/whoami")
        .header("origin", "https://acme.localhost")
        .await
        .assert_see("acme");
    app.get("/whoami")
        .header("origin", "http://localhost:5173")
        .await
        .assert_see("central");
    app.get("/whoami").await.assert_see("central");
    app.get("/whoami")
        .header("origin", "https://evil.test")
        .await
        .assert_status(404);
}

#[laravel::test]
async fn path_reads_the_route_parameter() {
    let dir = common::directory();
    let app = common::configure_with(&dir, path_routes)
        .with_envs([("TENANCY_IDENTIFICATION", "path")])
        .create();
    with_tenant(&app).await;

    app.get("/acme/dashboard")
        .await
        .assert_ok()
        .assert_see("tenant acme");
    app.get("/nobody/dashboard").await.assert_status(404);
    app.get("/").await.assert_ok().assert_see("central home");
}

#[laravel::test]
async fn subdomain_mode_only_accepts_subdomains_of_central_domains() {
    let dir = common::directory();
    let app = common::configure_in(&dir)
        .with_envs([("TENANCY_IDENTIFICATION", "subdomain")])
        .create();
    common::migrate(&app).await;
    common::create_tenant(&app, "acme", "acme").await;

    app.get("http://acme.localhost/")
        .await
        .assert_ok()
        .assert_see("tenant acme");
    app.get("http://acme.com/").await.assert_status(404);
}
