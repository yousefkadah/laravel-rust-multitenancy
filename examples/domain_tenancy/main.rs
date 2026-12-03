//! A tiny multi-tenant app: a central landing page on `localhost`, and a project list per tenant
//! on its own domain, such as `acme.localhost`. Nothing in the handlers mentions a tenant.
//!
//! It also uses two extension points: a [`LifecycleJob`] that gives every new tenant a first
//! project, and a not-found handler for hosts that name no tenant.
//!
//! ```shell
//! cargo run --example domain_tenancy --features sqlite -- migrate
//! cargo run --example domain_tenancy --features sqlite -- tenants:create acme --domain=acme
//! cargo run --example domain_tenancy --features sqlite -- tenants:create beta --domain=beta
//! cargo run --example domain_tenancy --features sqlite -- serve
//!
//! curl http://localhost:8000/
//! curl http://acme.localhost:8000/projects/add/website
//! curl http://acme.localhost:8000/projects     # [welcome, website]
//! curl http://beta.localhost:8000/projects     # [welcome]  -- beta has its own database
//! curl http://nope.localhost:8000/             # 404: No workspace lives here...
//! ```

use std::process::ExitCode;

use futures_util::future::BoxFuture;
use laravel::db;
use laravel::prelude::*;
use tenancy::prelude::*;

const BASE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/domain_tenancy");

fn main() -> ExitCode {
    std::fs::create_dir_all(format!("{BASE}/storage")).expect("the storage directory");
    let central = format!("sqlite://{BASE}/storage/central.sqlite?mode=rwc");

    let mut app = Application::configure()
        .with_env("APP_BASE_PATH", BASE)
        .with_env("DATABASE_URL", central)
        .with_env("TENANCY_SQLITE_DIRECTORY", format!("{BASE}/storage"))
        .with_providers(|providers| {
            providers.add(
                TenancyServiceProvider::new()
                    .tenant_migrations(laravel::db::migrations!(
                        "examples/domain_tenancy/migrations"
                    ))
                    .on_create(WelcomeProject)
                    .on_tenant_not_found(|_error: TenancyError, _request: Request| async {
                        Ok((
                            StatusCode::NOT_FOUND,
                            "No workspace lives here. Sign up at http://localhost:8000/",
                        )
                            .into_response())
                    }),
            );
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
            format!("Workspace of {}", current_id().unwrap_or_default())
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

/// Runs after a tenant's database is created and migrated: gives it a first project.
struct WelcomeProject;

impl LifecycleJob for WelcomeProject {
    fn name(&self) -> &'static str {
        "welcome_project"
    }

    fn run<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        tenant: &'a Tenant,
    ) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            tenancy
                .run(tenant, async {
                    db::query!("INSERT INTO projects (name) VALUES ('welcome')")
                        .insert()
                        .await
                })
                .await??;
            Ok(())
        })
    }
}
