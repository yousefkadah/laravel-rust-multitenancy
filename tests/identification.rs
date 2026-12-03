//! Identification: each strategy, the resolver cache, custom resolvers and the not-found
//! handler.

mod common;

use futures_util::future::BoxFuture;
use laravel::http::{IntoResponse, Redirect};
use laravel::prelude::*;
use laravel::testing::prelude::*;
use tenancy::identification::Resolver;
use tenancy::{IdentificationStrategy, NewTenant, Tenancy, TenancyConfig, TenancyError, Tenant};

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

fn cached_request_data_app() -> Application {
    common::configure_with(&common::directory(), shared_host_routes)
        .with_envs([
            ("TENANCY_IDENTIFICATION", "request_data"),
            ("TENANCY_RESOLVER_CACHE_TTL", "60"),
        ])
        .create()
}

#[laravel::test(app = cached_request_data_app)]
async fn the_resolver_cache_remembers_lookups_until_tenants_change(
    app: Application,
) -> laravel::Result<()> {
    with_tenant(&app).await;
    let tenancy = tenancy::tenancy().await?;
    app.get("/dashboard")
        .header("X-Tenant", "acme")
        .await
        .assert_see("tenant acme");
    app.get("/dashboard")
        .header("X-Tenant", "beta")
        .await
        .assert_status(404);

    // A change behind the service's back isn't seen while the lookup is remembered...
    let id = "acme";
    laravel::db::query!("DELETE FROM domains WHERE tenant_id = {id}")
        .delete()
        .await?;
    laravel::db::query!("DELETE FROM tenants WHERE id = {id}")
        .delete()
        .await?;
    app.get("/dashboard")
        .header("X-Tenant", "acme")
        .await
        .assert_see("tenant acme");
    tenancy.forget_lookups();
    app.get("/dashboard")
        .header("X-Tenant", "acme")
        .await
        .assert_status(404);

    // ...but every change through the service forgets the lookups, "no tenant" included.
    tenancy.create(NewTenant::with_id("beta")).await?;
    app.get("/dashboard")
        .header("X-Tenant", "beta")
        .await
        .assert_see("tenant beta");
    Ok(())
}

/// Request data from an API key instead of a tenant ID.
struct ApiKeyResolver;

impl Resolver for ApiKeyResolver {
    fn identifier(&self, request: &laravel::http::Request, _: &TenancyConfig) -> Option<String> {
        request.header("x-api-key").map(str::to_owned)
    }

    fn resolve<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        key: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        Box::pin(async move {
            let tenants = tenancy.all().await?;
            Ok(tenants
                .into_iter()
                .find(|tenant| tenant.get_str("api_key") == Some(key)))
        })
    }
}

fn api_key_app() -> Application {
    let dir = common::directory();
    common::configure_custom(
        &dir,
        &common::central_url(&dir),
        shared_host_routes,
        |provider| provider.resolver(IdentificationStrategy::RequestData, ApiKeyResolver),
    )
    .with_envs([("TENANCY_IDENTIFICATION", "request_data")])
    .create()
}

#[laravel::test(app = api_key_app)]
async fn custom_resolvers_replace_built_in_ones(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    tenancy::tenancy()
        .await?
        .create(NewTenant::with_id("acme").set("api_key", "secret-key"))
        .await?;

    app.get("/dashboard")
        .header("x-api-key", "secret-key")
        .await
        .assert_see("tenant acme");
    app.get("/dashboard")
        .header("x-api-key", "wrong-key")
        .await
        .assert_status(404);
    app.get("/dashboard")
        .header("X-Tenant", "acme")
        .await
        .assert_status(404);
    Ok(())
}

fn not_found_app() -> Application {
    let dir = common::directory();
    common::configure_custom(
        &dir,
        &common::central_url(&dir),
        common::routes,
        |provider| {
            provider.on_tenant_not_found(
                |error: TenancyError, _request: laravel::http::Request| async move {
                    assert!(matches!(
                        error,
                        TenancyError::TenantCouldNotBeIdentified { .. }
                    ));
                    Ok(Redirect::to("http://localhost/?unknown-workspace").into_response())
                },
            )
        },
    )
    .create()
}

#[laravel::test(app = not_found_app)]
async fn the_not_found_handler_answers_unknown_tenants(app: Application) {
    with_tenant(&app).await;
    let response = app.get("http://nobody.localhost/").await;
    response.assert_status(302);
    assert_eq!(
        response.header("location"),
        Some("http://localhost/?unknown-workspace")
    );
    app.get("http://acme.localhost/")
        .await
        .assert_see("tenant acme");
}

fn request_data_app() -> Application {
    common::configure_with(&common::directory(), shared_host_routes)
        .with_envs([("TENANCY_IDENTIFICATION", "request_data")])
        .create()
}

#[laravel::test(app = request_data_app)]
async fn pending_tenants_are_never_identified(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    let pending = tenancy::tenancy().await?.create_pending(1).await?;
    app.get("/dashboard")
        .header("X-Tenant", pending[0].id.as_str())
        .await
        .assert_status(404);
    Ok(())
}
