//! A tiny multi-tenant app: a central landing page on `localhost`, and a project list per tenant
//! on its own domain, such as `acme.localhost`. Nothing in the handlers mentions a tenant.
//!
//! ```shell
//! cargo run --example domain_tenancy --features sqlite -- migrate
//! cargo run --example domain_tenancy --features sqlite -- tenants:create acme --domain=acme
//! cargo run --example domain_tenancy --features sqlite -- tenants:create beta --domain=beta
//! cargo run --example domain_tenancy --features sqlite -- serve
//!
//! curl http://localhost:8000/
//! curl http://acme.localhost:8000/projects/add/website
//! curl http://acme.localhost:8000/projects     # [website]
//! curl http://beta.localhost:8000/projects     # []  -- beta has its own database
//! ```

use std::process::ExitCode;

use laravel::db;
use laravel::prelude::*;

const BASE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/domain_tenancy");

fn main() -> ExitCode {
    std::fs::create_dir_all(format!("{BASE}/storage")).expect("the storage directory");
    let central = format!("sqlite://{BASE}/storage/central.sqlite?mode=rwc");

    let mut app = Application::configure()
        .with_env("APP_BASE_PATH", BASE)
        .with_env("DATABASE_URL", central)
        .with_env("TENANCY_SQLITE_DIRECTORY", format!("{BASE}/storage"))
        .with_providers(|providers| {
            providers.add(tenancy::TenancyServiceProvider::new().tenant_migrations(
                laravel::db::migrations!("examples/domain_tenancy/migrations"),
            ));
        })
        .with_routing(|routing, _| {
            routing.web(routes);
        });
    if std::env::var("APP_ENV").is_err() {
        app = app.with_env("APP_ENV", "local");
    }
    if std::env::var("APP_KEY").is_err() {
        // A fixed key, for this example only. Generate your own with `key:generate`.
        app = app.with_env(
            "APP_KEY",
            "base64:ZGVtby1rZXktZm9yLXRoZS1leGFtcGxlLWFwcC0zMmI=",
        );
    }
    app.run()
}

fn routes(route: &mut Router) {
    tenancy::routes::central(route, |route| {
        route.get("/", async || "Welcome! Sign up to get your own workspace.");
    });

    tenancy::routes::tenant(route, |route| {
        route.get("/", async || {
            format!("Workspace of {}", tenancy::current_id().unwrap_or_default())
        });
        route.get("/projects", projects);
        route.get("/projects/add/{name}", add_project);
    });
}

/// Lists the projects of whichever tenant the request is for.
async fn projects() -> laravel::Result<String> {
    let names = db::query!("SELECT name FROM projects ORDER BY id")
        .select_as::<String>()
        .await?;
    Ok(format!("[{}]", names.join(", ")))
}

async fn add_project(Params(name): Params<String>) -> laravel::Result<String> {
    db::query!("INSERT INTO projects (name) VALUES ({name})")
        .insert()
        .await?;
    Ok(format!("Added {name}"))
}
