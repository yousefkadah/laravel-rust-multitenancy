//! The `tenancy:*` and `tenants:*` console commands. `tenants:run` has its own test binary,
//! `commands_tenants_run.rs`, because it sets the process-wide tenant.

mod common;

use laravel::testing::prelude::*;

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
async fn listing_shows_each_tenants_status(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    common::create_tenant(&app, "acme", "acme.localhost").await;
    common::create_tenant(&app, "beta", "beta.localhost").await;
    app.command("tenants:down --tenants=beta")
        .await
        .assert_successful();
    app.command("tenants:pending-create --count=1")
        .await
        .assert_successful();

    app.command("tenants:list")
        .await
        .assert_successful()
        .assert_output_contains("active")
        .assert_output_contains("maintenance")
        .assert_output_missing("pending");
    app.command("tenants:list --pending")
        .await
        .assert_output_contains("pending");
    Ok(())
}
