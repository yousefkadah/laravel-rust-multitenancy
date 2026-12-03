# Console commands

| Command | |
| --- | --- |
| `tenancy:install` | create `database/migrations/tenant`, print the setup steps |
| `tenants:list [--pending]` | tenants, their domains and status (`active`, `pending`, `maintenance`) |
| `tenants:create [id] [--domain=..]… [--data='{"plan":"pro"}']` | create a tenant and run the lifecycle |
| `tenants:delete <id>…` | delete tenants and their databases |
| `tenants:migrate [--fresh]` | run tenant migrations |
| `tenants:migrate-fresh` | drop every table, then migrate |
| `tenants:rollback` | forward-only notice |
| `tenants:seed` | run the tenant seeder |
| `tenants:run <command…>` | run any command once per tenant |
| `tenants:down [--secret=..] [--message=..] [--retry=..]` | maintenance mode on |
| `tenants:up` | maintenance mode off |
| `tenants:pending-create [--count=5]` | fill the pending pool |
| `tenants:pending-clear` | empty the pending pool |
| `tenants:domains list [tenant]` / `add <tenant> <domain>` / `remove <domain>` | manage domains |

Common flags: `--tenants=a,b` (default: every tenant), `--skip-failing`, `--parallel=N`.

## tenants:run

```shell
laravel tenants:run cache:clear
laravel tenants:run "users:import --fresh" --tenants=acme,beta
```

Each tenant gets a child process of your application with `TENANCY_RUN_TENANT=<id>`. At boot,
that process makes the tenant's connection the default and the tenant current, so the command is
scoped end to end, including jobs it dispatches.

## Your own

Each command is one file in `src/commands/`. Your own are ordinary Laravel Rust commands: take
`Inject<Tenancy>` and use `run_for_each` to run something in every tenant. See
[Architecture & extending](./architecture#a-command).
