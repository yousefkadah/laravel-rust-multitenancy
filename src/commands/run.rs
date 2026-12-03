//! `tenants:run`.

use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::provider::RUN_TENANT_ENV;
use crate::tenancy::Tenancy;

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
