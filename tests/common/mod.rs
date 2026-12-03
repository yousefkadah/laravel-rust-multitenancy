#![allow(dead_code)]

use std::path::{Path, PathBuf};

use laravel::db;
use laravel::foundation::ApplicationBuilder;
use laravel::prelude::*;
use laravel::queue::{IntoMiddleware, Queueable, job};
use laravel::testing::prelude::*;
use tenancy::TenancyServiceProvider;

/// A fresh directory for one test's databases and files.
pub fn directory() -> PathBuf {
    tempfile::tempdir().expect("a temporary directory").keep()
}

/// A test application whose central database and tenant databases live in `dir`.
pub fn configure_in(dir: &Path) -> ApplicationBuilder {
    configure_with(dir, routes)
}

/// A test application with routes of its own.
pub fn configure_with(dir: &Path, routes: fn(&mut Router)) -> ApplicationBuilder {
    configure_on(dir, &central_url(dir), routes)
}

/// A test application whose central database is `central`, a database URL.
pub fn configure_on(dir: &Path, central: &str, routes: fn(&mut Router)) -> ApplicationBuilder {
    configure_custom(dir, central, routes, |provider| provider)
}

/// The test provider: tenant migrations from `tests/migrations/tenant` and the notes seeder.
pub fn provider() -> TenancyServiceProvider {
    TenancyServiceProvider::new()
        .tenant_migrations(laravel::db::migrations!("tests/migrations/tenant"))
        .tenant_seeder(seed_notes)
}

/// A test application whose provider `customize` changes, such as to add a resolver.
pub fn configure_custom(
    dir: &Path,
    central: &str,
    routes: fn(&mut Router),
    customize: fn(TenancyServiceProvider) -> TenancyServiceProvider,
) -> ApplicationBuilder {
    let tenants = dir.display().to_string();
    Application::configure()
        .for_testing(dir)
        .with_envs([
            ("DATABASE_URL", central),
            ("TENANCY_SQLITE_DIRECTORY", tenants.as_str()),
            ("TENANCY_CENTRAL_DOMAINS", "localhost,127.0.0.1"),
        ])
        .with_providers(move |providers| {
            providers.add(customize(provider()));
        })
        .with_routing(move |routing, _| {
            routing.web(routes);
        })
}

/// The central SQLite database URL for `dir`.
pub fn central_url(dir: &Path) -> String {
    format!("sqlite://{}/central.sqlite?mode=rwc", dir.display())
}

/// A test application in a fresh directory whose provider `customize` changes.
pub fn configure_with_provider(
    customize: fn(TenancyServiceProvider) -> TenancyServiceProvider,
) -> ApplicationBuilder {
    let dir = directory();
    configure_custom(&dir, &central_url(&dir), routes, customize)
}

pub fn configure() -> ApplicationBuilder {
    configure_in(&directory())
}

pub fn create() -> Application {
    configure().create()
}

/// Run the central migrations.
pub async fn migrate(app: &Application) {
    app.command("migrate --force").await.assert_successful();
}

/// Create tenants through the console, as an operator would.
pub async fn create_tenant(app: &Application, id: &str, domain: &str) {
    app.command(&format!("tenants:create {id} --domain={domain}"))
        .await
        .assert_successful();
}

pub async fn seed_notes() -> laravel::Result<()> {
    let body = "seeded";
    db::query!("INSERT INTO notes (body) VALUES ({body})")
        .insert()
        .await?;
    Ok(())
}

pub fn routes(route: &mut Router) {
    tenancy::routes::central(route, |route| {
        route.get("/", async || "central home");
        route.get("/central-only", async || "central only");
    });

    tenancy::routes::tenant(route, |route| {
        route.get("/", async || {
            format!("tenant {}", tenancy::current_id().unwrap_or_default())
        });
        route.get("/notes", list_notes);
        route.get("/notes/add/{body}", add_note);
        route.get("/notes/queue/{body}", queue_note);
        route.get("/cache/put/{value}", cache_put);
        route.get("/cache/get", cache_get);
        route.get("/files/put/{name}", file_put);
        route.get("/central-count", central_count);
    });

    tenancy::routes::universal(route, |route| {
        route.get("/whoami", async || {
            tenancy::current_id().unwrap_or_else(|| "central".to_owned())
        });
    });
}

pub async fn list_notes() -> laravel::Result<String> {
    let rows = db::query!("SELECT body FROM notes ORDER BY id")
        .select_as::<String>()
        .await?;
    Ok(format!("notes: [{}]", rows.join(",")))
}

pub async fn add_note(Params(body): Params<String>) -> laravel::Result<String> {
    db::query!("INSERT INTO notes (body) VALUES ({body})")
        .insert()
        .await?;
    Ok("added".to_owned())
}

pub async fn queue_note(Params(body): Params<String>) -> laravel::Result<String> {
    AddNote { body }.dispatch().await?;
    Ok("queued".to_owned())
}

pub async fn cache_put(Params(value): Params<String>) -> laravel::Result<String> {
    laravel::cache::put("greeting", &value, std::time::Duration::from_secs(60)).await?;
    Ok("cached".to_owned())
}

pub async fn cache_get() -> laravel::Result<String> {
    let value: Option<String> = laravel::cache::get("greeting").await?;
    Ok(format!(
        "cache: {}",
        value.unwrap_or_else(|| "none".to_owned())
    ))
}

pub async fn file_put(Params(name): Params<String>) -> laravel::Result<String> {
    tenancy::storage::put(&name, "tenant file").await?;
    Ok("stored".to_owned())
}

pub async fn central_count() -> laravel::Result<String> {
    let count = tenancy::central(async {
        db::query!("SELECT COUNT(*) FROM tenants")
            .scalar::<i64>()
            .await
    })
    .await??
    .unwrap_or(0);
    Ok(format!("tenants: {count}"))
}

/// A queued job that writes to whichever database its tenant has.
#[derive(Queueable)]
pub struct AddNote {
    pub body: String,
}

#[job]
impl AddNote {
    fn middleware(&self) -> impl IntoMiddleware {
        tenancy::queue::tenant_aware
    }

    async fn handle(self) -> laravel::Result<()> {
        let body = format!(
            "{} (queued in {})",
            self.body,
            tenancy::current_id().unwrap_or_default()
        );
        db::query!("INSERT INTO notes (body) VALUES ({body})")
            .insert()
            .await?;
        Ok(())
    }
}
