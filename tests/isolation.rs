//! Tenants can't see each other's data: databases, cache, files and queued jobs.

mod common;

use std::sync::Mutex;

use futures_util::future::BoxFuture;
use tenancy::Tenant;
use tenancy::bootstrappers::{Bootstrapper, TenantScope, redis, url};

use laravel::testing::prelude::*;

#[laravel::test(app = common::create)]
async fn each_tenant_has_its_own_database(app: Application) {
    common::migrate(&app).await;
    common::create_tenant(&app, "acme", "acme.localhost").await;
    common::create_tenant(&app, "beta", "beta").await;

    app.get("http://acme.localhost/notes/add/hello-acme")
        .await
        .assert_ok();
    app.get("http://beta.localhost/notes/add/hello-beta")
        .await
        .assert_ok();

    app.get("http://acme.localhost/notes")
        .await
        .assert_ok()
        .assert_see("hello-acme")
        .assert_dont_see("hello-beta");
    app.get("http://beta.localhost/notes")
        .await
        .assert_ok()
        .assert_see("hello-beta")
        .assert_dont_see("hello-acme");

    // The central database never got a notes table.
    let central_notes = app
        .scope(async || {
            laravel::db::query!("SELECT COUNT(*) FROM notes")
                .scalar::<i64>()
                .await
        })
        .await;
    assert!(
        central_notes.is_err(),
        "the central database has no notes table"
    );

    // The escape hatch reaches the central database from inside a tenant.
    app.get("http://acme.localhost/central-count")
        .await
        .assert_ok()
        .assert_see("tenants: 2");
}

#[laravel::test(app = common::create)]
async fn routes_are_split_between_central_and_tenants(app: Application) {
    common::migrate(&app).await;
    common::create_tenant(&app, "acme", "acme.localhost").await;

    app.get("http://localhost/")
        .await
        .assert_ok()
        .assert_see("central home");
    app.get("http://acme.localhost/")
        .await
        .assert_ok()
        .assert_see("tenant acme");

    // Central-only routes refuse tenants, tenant routes refuse the central app.
    app.get("http://acme.localhost/central-only")
        .await
        .assert_status(404);
    app.get("http://localhost/notes").await.assert_status(404);

    // Universal routes work in both.
    app.get("http://localhost/whoami")
        .await
        .assert_ok()
        .assert_see("central");
    app.get("http://acme.localhost/whoami")
        .await
        .assert_ok()
        .assert_see("acme");

    // Unknown tenants are a 404.
    app.get("http://nobody.localhost/").await.assert_status(404);
    app.get("http://unknown.test/").await.assert_status(404);
}

#[laravel::test(app = common::create)]
async fn cache_keys_are_prefixed_per_tenant(app: Application) {
    common::migrate(&app).await;
    common::create_tenant(&app, "acme", "acme.localhost").await;
    common::create_tenant(&app, "beta", "beta.localhost").await;

    app.get("http://acme.localhost/cache/put/from-acme")
        .await
        .assert_ok();

    app.get("http://acme.localhost/cache/get")
        .await
        .assert_see("cache: from-acme");
    app.get("http://beta.localhost/cache/get")
        .await
        .assert_see("cache: none");

    let central: Option<String> = app
        .scope(async || laravel::cache::get("greeting").await.unwrap())
        .await;
    assert_eq!(
        central, None,
        "the central app doesn't see the tenant's key"
    );

    let raw: Option<String> = app
        .scope(async || {
            // The outer repository adds the application's cache prefix before the tenant prefix.
            let key = format!("tenant_acme_{}greeting", laravel::config().cache.prefix);
            laravel::cache::store("memory")
                .unwrap()
                .get(&key)
                .await
                .unwrap()
        })
        .await;
    assert_eq!(
        raw.as_deref(),
        Some("from-acme"),
        "the key is stored with the tenant prefix"
    );
}

#[laravel::test(app = common::create)]
async fn files_land_in_the_tenant_directory(app: Application) {
    common::migrate(&app).await;
    common::create_tenant(&app, "acme", "acme.localhost").await;

    app.get("http://acme.localhost/files/put/report.txt")
        .await
        .assert_ok();

    let base = app.config().app.base_path.clone();
    let local = match app.config().filesystems.disks.get("local") {
        Some(laravel::config::filesystems::DiskConfig::Local(disk)) => disk.root.clone(),
        _ => panic!("the local disk is local"),
    };
    let tenant_file = base.join(&local).join("tenantacme/report.txt");
    assert!(
        tenant_file.exists(),
        "{} should exist",
        tenant_file.display()
    );
    assert!(
        !base.join(&local).join("report.txt").exists(),
        "nothing lands in the shared root"
    );
}

#[laravel::test(app = common::create)]
async fn queued_jobs_run_as_the_tenant_that_dispatched_them(app: Application) {
    common::migrate(&app).await;
    common::create_tenant(&app, "acme", "acme.localhost").await;
    common::create_tenant(&app, "beta", "beta.localhost").await;

    app.get("http://acme.localhost/notes/queue/from-job")
        .await
        .assert_ok();

    app.get("http://acme.localhost/notes")
        .await
        .assert_see("from-job (queued in acme)");
    app.get("http://beta.localhost/notes")
        .await
        .assert_dont_see("from-job");
}

#[laravel::test(app = common::create)]
async fn locks_and_rate_limits_are_per_tenant(app: Application) -> laravel::Result<()> {
    use laravel::rate_limit::{self, Limit};
    use std::time::Duration;

    common::migrate(&app).await;
    let tenancy = tenancy::tenancy().await?;
    let acme = tenancy.create(tenancy::NewTenant::with_id("acme")).await?;
    let beta = tenancy.create(tenancy::NewTenant::with_id("beta")).await?;

    let held = tenancy
        .run(&acme, async {
            let first = laravel::cache::lock("report", Duration::from_secs(30))?;
            let second = laravel::cache::lock("report", Duration::from_secs(30))?;
            let acquired = (first.acquire().await?, second.acquire().await?);
            assert!(first.release().await?, "the owner releases its lock");
            Ok::<_, laravel::Error>(acquired)
        })
        .await??;
    assert_eq!(held, (true, false), "a held lock can't be taken twice");

    let limited = tenancy
        .run(&acme, async {
            let first = rate_limit::attempt("exports", Limit::per_minute(1)).await?;
            let second = rate_limit::attempt("exports", Limit::per_minute(1)).await?;
            Ok::<_, laravel::Error>((first.is_ok(), second.is_ok()))
        })
        .await??;
    assert_eq!(
        limited,
        (true, false),
        "the limit applies within the tenant"
    );

    let other = tenancy
        .run(&beta, async {
            let lock = laravel::cache::lock("report", Duration::from_secs(30))?
                .acquire()
                .await?;
            let limit = rate_limit::attempt("exports", Limit::per_minute(1))
                .await?
                .is_ok();
            Ok::<_, laravel::Error>((lock, limit))
        })
        .await??;
    assert_eq!(
        other,
        (true, true),
        "another tenant has its own locks and limits"
    );
    Ok(())
}

static RECORDED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Records when it runs, and which connection the `database` bootstrapper chose before it.
struct Recorder;

impl Bootstrapper for Recorder {
    fn name(&self) -> &'static str {
        "recorder"
    }

    fn bootstrap<'a>(&'a self, scope: &'a mut TenantScope) -> BoxFuture<'a, laravel::Result<()>> {
        let line = format!(
            "bootstrap {} on {}",
            scope.tenant().id,
            scope.connection().unwrap_or("none")
        );
        RECORDED.lock().unwrap().push(line);
        Box::pin(async { Ok(()) })
    }

    fn revert<'a>(&'a self, tenant: &'a Tenant) -> BoxFuture<'a, laravel::Result<()>> {
        RECORDED
            .lock()
            .unwrap()
            .push(format!("revert {}", tenant.id));
        Box::pin(async { Ok(()) })
    }
}

fn recorder_app() -> Application {
    common::configure_with_provider(|provider| provider.bootstrapper(Recorder)).create()
}

#[laravel::test(app = recorder_app)]
async fn custom_bootstrappers_run_after_the_built_in_ones(app: Application) {
    common::migrate(&app).await;
    common::create_tenant(&app, "acme", "acme.localhost").await;
    RECORDED.lock().unwrap().clear();

    app.get("http://acme.localhost/")
        .await
        .assert_see("tenant acme");
    assert_eq!(
        *RECORDED.lock().unwrap(),
        ["bootstrap acme on tenant:acme", "revert acme"]
    );
}

fn every_bootstrapper_app() -> Application {
    common::configure()
        .with_envs([
            (
                "TENANCY_BOOTSTRAPPERS",
                "database,cache,filesystem,queue,redis,log,url",
            ),
            ("APP_URL", "http://localhost:8000"),
        ])
        .create()
}

#[laravel::test(app = every_bootstrapper_app)]
async fn redis_keys_and_urls_follow_the_tenant(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    common::create_tenant(&app, "acme", "acme.localhost").await;
    let tenancy = tenancy::tenancy().await?;

    assert_eq!(redis::key("leaderboard"), "leaderboard");
    assert_eq!(
        url::to("/invoices").await?,
        "http://localhost:8000/invoices"
    );
    let (key, link) = tenancy
        .run_by_id("acme", async {
            (redis::key("leaderboard"), url::to("/invoices").await)
        })
        .await?;
    assert_eq!(key, "tenant_acme_leaderboard");
    assert_eq!(link?, "http://acme.localhost:8000/invoices");

    app.get("http://acme.localhost/notes").await.assert_ok();
    Ok(())
}
