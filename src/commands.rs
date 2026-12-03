//! The `tenancy:*` and `tenants:*` console commands. The names and flags match the sibling
//! package for Laravel Go.

use std::future::Future;

use futures_util::stream::{self, StreamExt};
use laravel::console::{Console, command};
use laravel::container::Inject;
use serde_json::{Map, Value};

use crate::provider::RUN_TENANT_ENV;
use crate::tenancy::{DownOptions, NewTenant, Tenancy};
use crate::tenant::Tenant;

/// Run `work` for each selected tenant, `parallel` at a time, printing one line per tenant.
/// Returns the exit code: `1` when a tenant failed.
async fn each<F, Fut>(
    console: &mut Console,
    tenancy: &Tenancy,
    ids: &[String],
    skip_failing: bool,
    parallel: usize,
    verb: &str,
    work: F,
) -> laravel::Result<u8>
where
    F: Fn(Tenant) -> Fut,
    Fut: Future<Output = laravel::Result<String>>,
{
    let tenants = tenancy.select(ids).await?;
    if tenants.is_empty() {
        console.info("No tenants.");
        return Ok(0);
    }
    let results: Vec<(String, laravel::Result<String>)> = stream::iter(tenants)
        .map(|tenant| {
            let id = tenant.id.clone();
            let future = work(tenant);
            async move { (id, future.await) }
        })
        .buffered(parallel.max(1))
        .collect()
        .await;

    let mut failed = false;
    for (id, result) in results {
        match result {
            Ok(message) => console.success(format!("{verb} tenant `{id}`: {message}")),
            Err(error) => {
                failed = true;
                console.error(format!("{verb} tenant `{id}` failed: {error}"));
                if !skip_failing {
                    return Ok(1);
                }
            }
        }
    }
    Ok(u8::from(failed && !skip_failing))
}

/// Set up multi-tenancy: create the tenant migrations directory and print the next steps.
#[command("tenancy:install")]
pub async fn install(console: &mut Console) -> laravel::Result<()> {
    let base = laravel::config().app.base_path.clone();
    let directory = base.join("database/migrations/tenant");
    tokio::fs::create_dir_all(&directory).await?;
    let keep = directory.join(".gitkeep");
    if !tokio::fs::try_exists(&keep).await? {
        tokio::fs::write(&keep, "").await?;
    }
    console.success("Created database/migrations/tenant for tenant migrations.");
    console.note(
        "Next steps",
        "1. Register the provider in src/app.rs:\n   providers.add(tenancy::TenancyServiceProvider::new()\n       \
         .tenant_migrations(laravel::db::migrations!(\"database/migrations/tenant\")));\n\
         2. Run `migrate` to create the tenants and domains tables.\n\
         3. Wrap your routes in tenancy::routes::central(..) and tenancy::routes::tenant(..).\n\
         4. Create a tenant: `tenants:create acme --domain=acme.localhost`.",
    );
    Ok(())
}

/// List the tenants and their domains.
#[command("tenants:list")]
pub async fn list(
    /// Also list tenants waiting in the pending pool.
    #[arg(long)]
    pending: bool,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<()> {
    let tenants = if pending {
        tenancy.all_with_pending().await?
    } else {
        tenancy.all().await?
    };
    let mut rows = Vec::new();
    for tenant in tenants {
        let domains = tenancy.domains(&tenant.id).await?;
        let domains: Vec<String> = domains.into_iter().map(|domain| domain.domain).collect();
        let state = if tenant.is_pending() {
            "pending"
        } else if tenant.is_down() {
            "down"
        } else {
            "up"
        };
        rows.push([tenant.id.clone(), domains.join(", "), state.to_owned()]);
    }
    console.table(["ID", "Domains", "State"], rows);
    Ok(())
}

/// Create a tenant: store it, then create, migrate and seed its database as configured.
#[command("tenants:create")]
pub async fn create(
    /// The tenant's ID, such as `acme`. Omit it to generate a UUID (or take a pending tenant).
    id: Option<String>,
    /// A domain or subdomain label for the tenant. Repeat it for several.
    #[arg(long = "domain")]
    domains: Vec<String>,
    /// Custom attributes as a JSON object, such as `{"plan":"pro"}`.
    #[arg(long)]
    data: Option<String>,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<()> {
    let data: Map<String, Value> = match data {
        Some(json) => serde_json::from_str(&json)
            .map_err(|error| laravel::Error::msg(format!("--data: {error}")))?,
        None => Map::new(),
    };
    let mut new = id
        .map_or_else(NewTenant::new, NewTenant::with_id)
        .data(data);
    for domain in domains {
        new = new.domain(domain);
    }
    let tenant = tenancy.create(new).await?;
    console.success(format!("Created tenant `{}`.", tenant.id));
    Ok(())
}

/// Delete a tenant, its domains and (unless turned off) its database.
#[command("tenants:delete")]
pub async fn delete(
    /// The tenants to delete.
    #[arg(required = true)]
    ids: Vec<String>,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<()> {
    for id in ids {
        tenancy.delete(&id).await?;
        console.success(format!("Deleted tenant `{id}`."));
    }
    Ok(())
}

/// Run the tenant migrations in every tenant database (or the ones `--tenants` names).
#[command("tenants:migrate")]
pub async fn migrate(
    /// Only these tenants, comma separated.
    #[arg(long, value_delimiter = ',')]
    tenants: Vec<String>,
    /// Keep going when a tenant fails.
    #[arg(long)]
    skip_failing: bool,
    /// Migrate this many tenants at once.
    #[arg(long, default_value_t = 1)]
    parallel: usize,
    /// Drop every table first, as `tenants:migrate-fresh` does.
    #[arg(long)]
    fresh: bool,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<u8> {
    let service: Tenancy = (*tenancy).clone();
    each(
        console,
        &tenancy,
        &tenants,
        skip_failing,
        parallel,
        "Migrated",
        |tenant| {
            let tenancy = service.clone();
            async move {
                let ran = if fresh {
                    tenancy.migrate_fresh(&tenant).await?
                } else {
                    tenancy.migrate(&tenant).await?
                };
                Ok(format!("{ran} migration(s)"))
            }
        },
    )
    .await
}

/// Drop every table in every tenant database, then run the tenant migrations.
#[command("tenants:migrate-fresh")]
pub async fn migrate_fresh(
    /// Only these tenants, comma separated.
    #[arg(long, value_delimiter = ',')]
    tenants: Vec<String>,
    /// Keep going when a tenant fails.
    #[arg(long)]
    skip_failing: bool,
    /// Migrate this many tenants at once.
    #[arg(long, default_value_t = 1)]
    parallel: usize,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<u8> {
    let service: Tenancy = (*tenancy).clone();
    each(
        console,
        &tenancy,
        &tenants,
        skip_failing,
        parallel,
        "Migrated",
        |tenant| {
            let tenancy = service.clone();
            async move {
                Ok(format!(
                    "{} migration(s)",
                    tenancy.migrate_fresh(&tenant).await?
                ))
            }
        },
    )
    .await
}

/// Roll back tenant migrations. Laravel Rust migrations are forward-only, so this explains how to
/// undo a change instead.
#[command("tenants:rollback")]
pub async fn rollback(
    /// Only these tenants, comma separated.
    #[arg(long, value_delimiter = ',')]
    tenants: Vec<String>,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<u8> {
    for tenant in tenancy.select(&tenants).await? {
        laravel::event::dispatch(crate::events::RollingBackDatabase { tenant }).await?;
    }
    console.error(
        "Laravel Rust migrations are forward-only: add a new tenant migration that undoes the change, \
         then run `tenants:migrate`. To start over, run `tenants:migrate-fresh`.",
    );
    Ok(1)
}

/// Run the tenant seeder in every tenant database.
#[command("tenants:seed")]
pub async fn seed(
    /// Only these tenants, comma separated.
    #[arg(long, value_delimiter = ',')]
    tenants: Vec<String>,
    /// Keep going when a tenant fails.
    #[arg(long)]
    skip_failing: bool,
    /// Seed this many tenants at once.
    #[arg(long, default_value_t = 1)]
    parallel: usize,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<u8> {
    let service: Tenancy = (*tenancy).clone();
    each(
        console,
        &tenancy,
        &tenants,
        skip_failing,
        parallel,
        "Seeded",
        |tenant| {
            let tenancy = service.clone();
            async move {
                tenancy.seed(&tenant).await?;
                Ok("done".to_owned())
            }
        },
    )
    .await
}

/// Run any console command once per tenant, with the whole command scoped to the tenant.
///
/// Each run is a child process of the application with `TENANCY_RUN_TENANT` set, so the
/// command's database, cache, files and dispatched jobs all belong to the tenant.
#[command("tenants:run", trailing_var_arg = true)]
pub async fn run(
    /// Only these tenants, comma separated.
    #[arg(long, value_delimiter = ',')]
    tenants: Vec<String>,
    /// Keep going when a tenant fails.
    #[arg(long)]
    skip_failing: bool,
    /// The command to run, with its arguments, such as `cache:clear` or `"users:import --fresh"`.
    #[arg(required = true, allow_hyphen_values = true, num_args = 1..)]
    command: Vec<String>,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<u8> {
    let arguments: Vec<String> = if command.len() == 1 {
        command[0].split_whitespace().map(str::to_owned).collect()
    } else {
        command
    };
    let executable = match std::env::var("TENANCY_RUN_EXECUTABLE") {
        Ok(path) if !path.is_empty() => std::path::PathBuf::from(path),
        _ => std::env::current_exe()?,
    };

    let mut failed = false;
    for tenant in tenancy.select(&tenants).await? {
        console.step(format!("Tenant `{}`: {}", tenant.id, arguments.join(" ")));
        let status = tokio::process::Command::new(&executable)
            .args(&arguments)
            .env(RUN_TENANT_ENV, &tenant.id)
            .status()
            .await?;
        if !status.success() {
            failed = true;
            console.error(format!("Tenant `{}` failed with {status}.", tenant.id));
            if !skip_failing {
                return Ok(1);
            }
        }
    }
    Ok(u8::from(failed && !skip_failing))
}

/// Put tenants into maintenance mode: their requests get a `503`.
#[command("tenants:down")]
pub async fn down(
    /// Only these tenants, comma separated. Every tenant when omitted.
    #[arg(long, value_delimiter = ',')]
    tenants: Vec<String>,
    /// A secret that lets you through with `?bypass=<secret>`.
    #[arg(long)]
    secret: Option<String>,
    /// The message to show.
    #[arg(long)]
    message: Option<String>,
    /// Seconds after which clients should retry.
    #[arg(long)]
    retry: Option<u64>,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<()> {
    for tenant in tenancy.select(&tenants).await? {
        let options = DownOptions {
            secret: secret.clone(),
            message: message.clone(),
            retry,
        };
        tenancy.down(&tenant.id, options).await?;
        console.success(format!("Tenant `{}` is down for maintenance.", tenant.id));
    }
    Ok(())
}

/// Bring tenants out of maintenance mode.
#[command("tenants:up")]
pub async fn up(
    /// Only these tenants, comma separated. Every tenant when omitted.
    #[arg(long, value_delimiter = ',')]
    tenants: Vec<String>,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<()> {
    for tenant in tenancy.select(&tenants).await? {
        tenancy.up(&tenant.id).await?;
        console.success(format!("Tenant `{}` is up.", tenant.id));
    }
    Ok(())
}

/// Create tenants into the pending pool, with their databases ready.
#[command("tenants:pending-create")]
pub async fn pending_create(
    /// How many pending tenants to create.
    #[arg(long, default_value_t = 5)]
    count: usize,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<()> {
    let created = tenancy.create_pending(count).await?;
    console.success(format!("Created {} pending tenant(s).", created.len()));
    Ok(())
}

/// Delete every tenant in the pending pool.
#[command("tenants:pending-clear")]
pub async fn pending_clear(console: &mut Console, tenancy: Inject<Tenancy>) -> laravel::Result<()> {
    let cleared = tenancy.clear_pending().await?;
    console.success(format!("Deleted {cleared} pending tenant(s)."));
    Ok(())
}

/// List, add or remove tenant domains: `tenants:domains list [tenant]`,
/// `tenants:domains add <tenant> <domain>`, `tenants:domains remove <domain>`.
#[command("tenants:domains")]
pub async fn domains(
    /// `list`, `add` or `remove`.
    #[arg(default_value = "list")]
    action: String,
    /// The tenant (for `list` and `add`) or the domain (for `remove`).
    first: Option<String>,
    /// The domain to add.
    second: Option<String>,
    console: &mut Console,
    tenancy: Inject<Tenancy>,
) -> laravel::Result<u8> {
    match action.as_str() {
        "list" => {
            let domains = match first {
                Some(id) => tenancy.domains(&id).await?,
                None => tenancy.all_domains().await?,
            };
            console.table(
                ["Domain", "Tenant"],
                domains
                    .into_iter()
                    .map(|domain| [domain.domain, domain.tenant_id]),
            );
            Ok(0)
        }
        "add" => {
            let (Some(id), Some(domain)) = (first, second) else {
                console.error("Usage: tenants:domains add <tenant> <domain>");
                return Ok(1);
            };
            let domain = tenancy.add_domain(&id, &domain).await?;
            console.success(format!("Added `{}` to tenant `{id}`.", domain.domain));
            Ok(0)
        }
        "remove" => {
            let Some(domain) = first else {
                console.error("Usage: tenants:domains remove <domain>");
                return Ok(1);
            };
            if tenancy.remove_domain(&domain).await? {
                console.success(format!("Removed `{domain}`."));
                Ok(0)
            } else {
                console.error(format!("No tenant has the domain `{domain}`."));
                Ok(1)
            }
        }
        other => {
            console.error(format!(
                "Unknown action `{other}`: use list, add or remove."
            ));
            Ok(1)
        }
    }
}
