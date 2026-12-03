//! Creating, changing and deleting tenants: the lifecycle pipelines, ID generation, the
//! repository, and running code as tenants.

mod common;

use std::sync::Mutex;
use std::time::Duration;

use futures_util::future::BoxFuture;
use laravel::event;
use laravel::testing::prelude::*;
use tenancy::events::{
    DatabaseCreated, DatabaseDeleted, DatabaseMigrated, DomainCreated, TenancyInitialized,
    TenantCreated, TenantDeleted,
};
use tenancy::lifecycle::LifecycleJob;
use tenancy::tenant::{CachedTenantRepository, DatabaseTenantRepository};
use tenancy::{ExecutionMode, NewTenant, Tenancy, TenancyError, Tenant};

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

static FAREWELLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Marks every new tenant as welcomed.
struct Welcome;

impl LifecycleJob for Welcome {
    fn name(&self) -> &'static str {
        "welcome"
    }

    fn run<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        tenant: &'a Tenant,
    ) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let mut tenant = tenant.clone();
            tenant.set("welcomed", true);
            tenancy.update(&tenant).await.map(|_| ())
        })
    }
}

/// Records deleted tenants, and how many domains they had left by then.
struct Farewell;

impl LifecycleJob for Farewell {
    fn name(&self) -> &'static str {
        "farewell"
    }

    fn run<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        tenant: &'a Tenant,
    ) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let domains = tenancy.domains(&tenant.id).await?.len();
            FAREWELLS
                .lock()
                .unwrap()
                .push(format!("{} with {domains} domains", tenant.id));
            Ok(())
        })
    }
}

fn custom_lifecycle_app() -> Application {
    common::configure_with_provider(|provider| {
        provider
            .on_create(Welcome)
            .on_delete(Farewell)
            .id_generator(|| format!("t{}", uuid::Uuid::new_v4().simple()))
    })
    .create()
}

#[laravel::test(app = custom_lifecycle_app)]
async fn custom_jobs_and_id_generators_plug_into_the_lifecycle(
    app: Application,
) -> laravel::Result<()> {
    common::migrate(&app).await;
    let tenancy = tenancy::tenancy().await?;

    let tenant = tenancy
        .create(NewTenant::new().domain("generated.localhost"))
        .await?;
    assert!(tenant.id.starts_with('t') && tenant.id.len() == 33);
    let stored = tenancy.find_or_fail(&tenant.id).await?;
    assert_eq!(stored.get::<bool>("welcomed"), Some(true));

    tenancy.delete(&tenant.id).await?;
    assert_eq!(
        *FAREWELLS.lock().unwrap(),
        [format!("{} with 0 domains", tenant.id)]
    );
    Ok(())
}

fn cached_repository_app() -> Application {
    common::configure_with_provider(|provider| {
        provider.repository(|central| {
            CachedTenantRepository::new(
                DatabaseTenantRepository::new(central),
                Duration::from_secs(60),
            )
        })
    })
    .create()
}

#[laravel::test(app = cached_repository_app)]
async fn a_cached_repository_remembers_lookups(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    let tenancy = tenancy::tenancy().await?;
    tenancy.create(NewTenant::with_id("acme")).await?;
    assert!(tenancy.find("acme").await?.is_some());

    let id = "acme";
    laravel::db::query!("DELETE FROM tenants WHERE id = {id}")
        .delete()
        .await?;
    assert!(tenancy.find("acme").await?.is_some(), "remembered");
    tenancy.forget_lookups();
    assert!(tenancy.find("acme").await?.is_none());
    Ok(())
}

fn queued_lifecycle_app() -> Application {
    common::configure()
        .with_envs([("TENANCY_QUEUE_LIFECYCLE", "true")])
        .create()
}

#[laravel::test(app = queued_lifecycle_app)]
async fn the_create_pipeline_can_run_as_a_queued_job(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    let tenancy = tenancy::tenancy().await?;
    assert_eq!(tenancy.config().lifecycle_mode(), ExecutionMode::Queued);

    tenancy.create(NewTenant::with_id("acme")).await?;
    assert!(
        database_file(&app, "acme").exists(),
        "the sync queue ran the job"
    );
    Ok(())
}
