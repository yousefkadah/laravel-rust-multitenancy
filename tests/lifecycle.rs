//! Creating, changing and deleting tenants, and the commands that do it.

mod common;

use laravel::event;
use laravel::testing::prelude::*;
use tenancy::events::{
    DatabaseCreated, DatabaseDeleted, DatabaseMigrated, DomainCreated, TenancyInitialized,
    TenantCreated, TenantDeleted,
};
use tenancy::{DownOptions, NewTenant, TenancyError};

fn database_file(app: &Application, id: &str) -> std::path::PathBuf {
    app.config()
        .app
        .base_path
        .join(format!("tenant{id}.sqlite"))
}

#[laravel::test(app = common::create)]
async fn creating_and_deleting_a_tenant_manages_its_database(
    app: Application,
) -> laravel::Result<()> {
    common::migrate(&app).await;
    let events = event::fake();
    let tenancy = tenancy::tenancy().await?;

    let tenant = tenancy
        .create(
            NewTenant::with_id("acme")
                .domain("acme.localhost")
                .set("plan", "pro"),
        )
        .await?;
    assert_eq!(tenant.get_str("plan"), Some("pro"));
    assert!(database_file(&app, "acme").exists());
    events.assert_dispatched::<TenantCreated>();
    events.assert_dispatched::<DomainCreated>();
    events.assert_dispatched::<DatabaseCreated>();
    events.assert_dispatched::<DatabaseMigrated>();

    let found = tenancy
        .find_by_domain("ACME.localhost")
        .await?
        .expect("found by domain");
    assert_eq!(found.id, "acme");
    assert_eq!(tenancy.domains("acme").await?.len(), 1);

    let notes = tenancy
        .run(&tenant, async {
            laravel::db::query!("SELECT COUNT(*) FROM notes")
                .scalar::<i64>()
                .await
        })
        .await??;
    assert_eq!(notes, Some(0), "the tenant database is migrated");
    events.assert_dispatched::<TenancyInitialized>();

    tenancy.delete("acme").await?;
    assert!(!database_file(&app, "acme").exists());
    assert!(tenancy.find("acme").await?.is_none());
    assert!(tenancy.find_by_domain("acme.localhost").await?.is_none());
    events.assert_dispatched::<DatabaseDeleted>();
    events.assert_dispatched::<TenantDeleted>();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn ids_and_domains_are_validated(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    let tenancy = tenancy::tenancy().await?;

    for bad in ["bad id", "x;DROP TABLE tenants", "../etc", ""] {
        let error = tenancy
            .create(NewTenant::with_id(bad))
            .await
            .expect_err("invalid id");
        assert!(error.is::<TenancyError>(), "{bad}: {error}");
    }
    tenancy
        .create(NewTenant::with_id("acme").domain("acme.localhost"))
        .await?;
    let taken = tenancy
        .create(NewTenant::with_id("beta").domain("acme.localhost"))
        .await
        .expect_err("domain taken");
    assert!(taken.to_string().contains("already belongs"), "{taken}");
    assert!(
        tenancy.create(NewTenant::with_id("acme")).await.is_err(),
        "duplicate id"
    );
    assert!(
        tenancy.find("beta").await?.is_none(),
        "nothing was stored for the failed create"
    );

    let generated = tenancy.create(NewTenant::new().without_pool()).await?;
    assert_eq!(generated.id.len(), 36, "a UUIDv7");
    Ok(())
}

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
async fn console_commands_manage_tenants(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    app.command(r#"tenants:create acme --domain=acme.localhost --data='{"plan":"pro"}'"#)
        .await
        .assert_successful();
    common::create_tenant(&app, "beta", "beta.localhost").await;

    app.command("tenants:list")
        .await
        .assert_successful()
        .assert_output_contains("acme.localhost");
    app.command("tenants:migrate --parallel=2")
        .await
        .assert_successful();
    app.command("tenants:migrate --tenants=acme --fresh")
        .await
        .assert_successful();
    app.command("tenants:seed --tenants=beta")
        .await
        .assert_successful();
    app.get("http://beta.localhost/notes")
        .await
        .assert_see("seeded");
    app.get("http://acme.localhost/notes")
        .await
        .assert_dont_see("seeded");
    app.command("tenants:rollback").await.assert_exit_code(1);
    app.command("tenants:migrate --tenants=nobody")
        .await
        .assert_failed();

    app.command("tenants:domains add acme acme.test")
        .await
        .assert_successful();
    app.get("http://acme.test/")
        .await
        .assert_ok()
        .assert_see("tenant acme");
    app.command("tenants:domains list acme")
        .await
        .assert_output_contains("acme.test");
    app.command("tenants:domains remove acme.test")
        .await
        .assert_successful();
    app.get("http://acme.test/").await.assert_status(404);

    app.command("tenants:delete beta").await.assert_successful();
    assert!(tenancy::tenancy().await?.find("beta").await?.is_none());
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

#[laravel::test(app = common::create)]
async fn run_for_each_and_central(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    let tenancy = tenancy::tenancy().await?;
    tenancy.create(NewTenant::with_id("acme")).await?;
    tenancy.create(NewTenant::with_id("beta")).await?;

    let results = tenancy
        .run_for_each(&[], |tenant| async move {
            let body = tenant.id.clone();
            laravel::db::query!("INSERT INTO notes (body) VALUES ({body})")
                .insert()
                .await?;
            let inside = tenancy::central(async {
                laravel::db::query!("SELECT COUNT(*) FROM tenants")
                    .scalar::<i64>()
                    .await
            })
            .await??;
            Ok(inside)
        })
        .await?;
    assert_eq!(results.len(), 2);
    for (_, result) in results {
        assert_eq!(result?, Some(2));
    }
    assert!(tenancy::current().is_none(), "tenancy ended");
    Ok(())
}
