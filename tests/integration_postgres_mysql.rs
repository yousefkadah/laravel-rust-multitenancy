//! The database managers against real PostgreSQL and MySQL servers.
//!
//! These run when the driver's feature is on and its URL is set, such as:
//!
//! ```shell
//! TENANCY_TEST_POSTGRES_URL=postgres://postgres:secret@127.0.0.1:5432/postgres \
//! TENANCY_TEST_MYSQL_URL=mysql://root:secret@127.0.0.1:3306/mysql \
//! cargo test --features sqlite,postgres,mysql --test integration_postgres_mysql
//! ```

#![cfg(any(feature = "postgres", feature = "mysql"))]

mod common;

use laravel::testing::prelude::*;
use tenancy::NewTenant;

/// The tests share each server's central database: migrate it one test at a time.
static MIGRATING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn migrate(app: &Application) {
    let _guard = MIGRATING.lock().await;
    common::migrate(app).await;
}

/// Unique tenant IDs, since the servers outlive test runs.
fn unique(name: &str) -> String {
    let stamp = uuid::Uuid::now_v7().simple().to_string();
    format!("{name}{}", &stamp[stamp.len() - 10..])
}

/// Create two tenants on `url`, prove their databases are isolated, then delete them and prove
/// their databases are gone. `exists` asks the server whether a tenant database exists.
async fn isolation_on(url: &str, envs: &[(&str, &str)], exists: &str) {
    let dir = common::directory();
    let app = common::configure_on(&dir, url, common::routes)
        .with_envs(envs.iter().copied())
        .create();
    migrate(&app).await;

    let (a, b) = (unique("a"), unique("b"));
    let (host_a, host_b) = (format!("{a}.localhost"), format!("{b}.localhost"));
    common::create_tenant(&app, &a, &host_a).await;
    common::create_tenant(&app, &b, &host_b).await;

    app.get(format!("http://{host_a}/notes/add/from-a"))
        .await
        .assert_ok();
    app.get(format!("http://{host_a}/notes"))
        .await
        .assert_see("from-a");
    app.get(format!("http://{host_b}/notes"))
        .await
        .assert_ok()
        .assert_dont_see("from-a");
    app.get(format!("http://{host_b}/notes/queue/job-b"))
        .await
        .assert_ok();
    app.get(format!("http://{host_b}/notes"))
        .await
        .assert_see("job-b (queued in");
    app.get(format!("http://{host_a}/notes"))
        .await
        .assert_dont_see("job-b");

    let name = format!("tenant{a}");
    let query = exists.to_owned();
    let before = app
        .scope(async || {
            let central = laravel::db::default_connection().unwrap();
            central
                .query(laravel::db::sqlx::AssertSqlSafe(query.clone()))
                .bind(name.clone())
                .scalar::<i64>()
                .await
                .unwrap()
        })
        .await;
    assert!(before.is_some(), "tenant{a} exists");

    app.command(&format!("tenants:migrate --tenants={a},{b} --parallel=2"))
        .await
        .assert_successful();
    app.command(&format!("tenants:migrate-fresh --tenants={a}"))
        .await
        .assert_successful();
    app.get(format!("http://{host_a}/notes"))
        .await
        .assert_dont_see("from-a");

    app.command(&format!("tenants:delete {a} {b}"))
        .await
        .assert_successful();
    let after = app
        .scope(async || {
            let central = laravel::db::default_connection().unwrap();
            central
                .query(laravel::db::sqlx::AssertSqlSafe(query.clone()))
                .bind(name.clone())
                .scalar::<i64>()
                .await
                .unwrap()
        })
        .await;
    assert!(after.is_none(), "tenant{a} was dropped");

    let leftovers = app
        .scope(async || tenancy::tenancy().await.unwrap().find(&a).await.unwrap())
        .await;
    assert!(leftovers.is_none());
}

#[cfg(feature = "postgres")]
fn postgres_url() -> Option<String> {
    std::env::var("TENANCY_TEST_POSTGRES_URL")
        .ok()
        .filter(|url| !url.is_empty())
}

#[cfg(feature = "postgres")]
#[laravel::test]
async fn postgres_database_per_tenant() {
    let Some(url) = postgres_url() else {
        eprintln!("TENANCY_TEST_POSTGRES_URL isn't set: skipping");
        return;
    };
    isolation_on(
        &url,
        &[],
        "SELECT 1::BIGINT FROM pg_database WHERE datname = $1",
    )
    .await;
}

#[cfg(feature = "postgres")]
#[laravel::test]
async fn postgres_schema_per_tenant() {
    let Some(url) = postgres_url() else {
        eprintln!("TENANCY_TEST_POSTGRES_URL isn't set: skipping");
        return;
    };
    isolation_on(
        &url,
        &[("TENANCY_POSTGRES_MODE", "schema")],
        "SELECT 1::BIGINT FROM information_schema.schemata WHERE schema_name = $1",
    )
    .await;
}

#[cfg(feature = "mysql")]
#[laravel::test]
async fn mysql_database_per_tenant() {
    let Some(url) = std::env::var("TENANCY_TEST_MYSQL_URL")
        .ok()
        .filter(|url| !url.is_empty())
    else {
        eprintln!("TENANCY_TEST_MYSQL_URL isn't set: skipping");
        return;
    };
    isolation_on(
        &url,
        &[],
        "SELECT CAST(1 AS SIGNED) FROM information_schema.SCHEMATA WHERE SCHEMA_NAME = ?",
    )
    .await;
}

#[cfg(feature = "postgres")]
#[laravel::test]
async fn postgres_tenants_can_bring_their_own_database() {
    let Some(url) = postgres_url() else {
        return;
    };
    let dir = common::directory();
    let app = common::configure_on(&dir, &url, common::routes).create();
    migrate(&app).await;
    let id = unique("own");
    let name = format!("custom_{id}");
    app.scope(async || {
        let tenancy = tenancy::tenancy().await.unwrap();
        let tenant = tenancy
            .create(NewTenant::with_id(&id).set("tenancy_db_name", &name))
            .await
            .unwrap();
        assert_eq!(tenancy.database(&tenant).unwrap().name, name);
        tenancy.delete(&id).await.unwrap();
    })
    .await;
}
