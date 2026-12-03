//! The optional features: maintenance mode, the pending pool, impersonation, tenant assets,
//! tenant settings, cross-domain URLs and features of the application's own.

mod common;

use laravel::container::Registrar;
use laravel::http::Request;
use laravel::prelude::*;
use laravel::testing::prelude::*;
use tenancy::features::Feature;
use tenancy::{DownOptions, NewTenant, TenancyConfig};

#[laravel::test(app = common::create)]
async fn maintenance_mode_answers_503_with_a_bypass(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    common::create_tenant(&app, "acme", "acme.localhost").await;

    app.command("tenants:down --tenants=acme --secret=let-me-in")
        .await
        .assert_successful();
    app.get("http://acme.localhost/").await.assert_status(503);
    let bypass = app.get("http://acme.localhost/?bypass=let-me-in").await;
    bypass.assert_ok();
    assert!(
        bypass
            .header("set-cookie")
            .is_some_and(|cookie| cookie.contains("tenancy_bypass=let-me-in"))
    );
    app.get("http://acme.localhost/")
        .header("cookie", "tenancy_bypass=let-me-in")
        .await
        .assert_ok();

    let tenancy = tenancy::tenancy().await?;
    tenancy.up("acme").await?;
    app.get("http://acme.localhost/").await.assert_ok();
    tenancy.down("acme", DownOptions::default()).await?;
    app.get("http://acme.localhost/?bypass=")
        .await
        .assert_status(503);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn pending_tenants_are_pulled_by_sign_ups(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    app.command("tenants:pending-create --count=2")
        .await
        .assert_successful();
    let tenancy = tenancy::tenancy().await?;
    assert_eq!(tenancy.pending().await?.len(), 2);
    assert!(
        tenancy.all().await?.is_empty(),
        "pending tenants aren't listed"
    );

    let pulled = tenancy
        .create(
            NewTenant::new()
                .domain("fresh.localhost")
                .set("plan", "trial"),
        )
        .await?;
    assert!(!pulled.is_pending());
    assert_eq!(pulled.get_str("plan"), Some("trial"));
    assert_eq!(tenancy.pending().await?.len(), 1);
    app.get("http://fresh.localhost/notes").await.assert_ok();

    app.command("tenants:pending-clear")
        .await
        .assert_successful();
    assert!(tenancy.pending().await?.is_empty());
    assert_eq!(tenancy.all().await?.len(), 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn impersonation_tokens_work_once_in_their_tenant(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    let tenancy = tenancy::tenancy().await?;
    let acme = tenancy.create(NewTenant::with_id("acme")).await?;
    let beta = tenancy.create(NewTenant::with_id("beta")).await?;

    let token = tenancy::features::impersonate(&acme, 7, "/dashboard", None).await?;
    let wrong = tenancy
        .run(
            &beta,
            tenancy::features::consume_impersonation(&token.token),
        )
        .await?;
    assert!(wrong.is_err(), "a token only works in its tenant");

    let token = tenancy::features::impersonate(&acme, 7, "/dashboard", None).await?;
    let used = tenancy
        .run(
            &acme,
            tenancy::features::consume_impersonation(&token.token),
        )
        .await??;
    assert_eq!(
        (used.user_id.as_str(), used.redirect_url.as_str()),
        ("7", "/dashboard")
    );
    let again = tenancy
        .run(
            &acme,
            tenancy::features::consume_impersonation(&token.token),
        )
        .await?;
    assert!(again.is_err(), "a token works once");
    Ok(())
}

fn feature_routes(route: &mut Router) {
    tenancy::routes::tenant(route, |route| {
        route.get("/logo/put", put_logo);
        route.get("/color", color);
    });
    tenancy::routes::central(route, |route| {
        route.get("/go", go_to_acme);
    });
}

async fn put_logo() -> laravel::Result<String> {
    tenancy::storage::disk("public")?
        .put("logo.txt", "acme logo")
        .await?;
    Ok(tenancy::features::tenant_asset("logo.txt"))
}

async fn color() -> String {
    tenancy::features::setting("color", "blue".to_owned())
}

async fn go_to_acme(request: Request) -> String {
    tenancy::features::url_on(&request, "acme.localhost", "/color")
}

/// A per-tenant `robots.txt`, registered as a feature of the application's own.
struct Robots;

impl Feature for Robots {
    fn name(&self) -> &'static str {
        "robots"
    }

    fn register(&self, app: &mut Registrar, _config: &TenancyConfig) {
        app.routing().web(|route| {
            route.get("/robots.txt", async || {
                tenancy::features::setting("robots", "User-agent: *".to_owned())
            });
        });
    }
}

fn features_app() -> Application {
    let dir = common::directory();
    common::configure_custom(
        &dir,
        &common::central_url(&dir),
        feature_routes,
        |provider| provider.feature(Robots),
    )
    .create()
}

#[laravel::test(app = features_app)]
async fn assets_settings_redirects_and_custom_features(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    let tenancy = tenancy::tenancy().await?;
    tenancy
        .create(
            NewTenant::with_id("acme")
                .domain("acme.localhost")
                .set("color", "red")
                .set("robots", "Disallow: /"),
        )
        .await?;
    tenancy
        .create(NewTenant::with_id("beta").domain("beta.localhost"))
        .await?;

    app.get("http://acme.localhost/logo/put")
        .await
        .assert_see("/tenancy/assets/logo.txt");
    app.get("http://acme.localhost/tenancy/assets/logo.txt")
        .await
        .assert_ok()
        .assert_see("acme logo");
    app.get("http://beta.localhost/tenancy/assets/logo.txt")
        .await
        .assert_status(404);
    app.get("http://localhost/tenancy/assets/logo.txt")
        .await
        .assert_status(404);

    app.get("http://acme.localhost/color")
        .await
        .assert_see("red");
    app.get("http://beta.localhost/color")
        .await
        .assert_see("blue");
    app.get("http://localhost/go")
        .await
        .assert_see("http://acme.localhost/color");

    app.get("http://acme.localhost/robots.txt")
        .await
        .assert_see("Disallow: /");
    app.get("http://beta.localhost/robots.txt")
        .await
        .assert_see("User-agent: *");
    Ok(())
}
