# Multi-database tenancy

Tenant databases copy a **template connection** — the central one, unless
`TENANCY_DB_TEMPLATE_CONNECTION` or the tenant's `tenancy_db_connection` names another — and change
only what makes them the tenant's:

| Driver | Tenant database | Manager |
| --- | --- | --- |
| SQLite | `<TENANCY_SQLITE_DIRECTORY>/tenant<id>.sqlite` | creates/deletes the file (and `-wal`, `-shm`) |
| PostgreSQL | `CREATE DATABASE "tenant<id>"` | `DROP DATABASE … WITH (FORCE)` |
| PostgreSQL, `TENANCY_POSTGRES_MODE=schema` | `CREATE SCHEMA "tenant<id>"` in the central database, used through `search_path` | `DROP SCHEMA … CASCADE` |
| MySQL / MariaDB | `` CREATE DATABASE `tenant<id>` `` (utf8mb4) | `DROP DATABASE` |

Names are `TENANCY_DB_PREFIX + id + TENANCY_DB_SUFFIX`. Every name is checked against
`[A-Za-z0-9_-]` (63 characters at most) and quoted, so a tenant ID can never inject SQL.

## Per-tenant overrides

Set these in a tenant's `data`:

| Key | |
| --- | --- |
| `tenancy_db_name` | use this database name |
| `tenancy_db_connection` | copy this connection instead of the template |
| `tenancy_db_username`, `tenancy_db_password` | connect as this user |
| `tenancy_db_host` | connect to this host (`host` or `host:port`) |
| `tenancy_create_database: false` | the database exists already: don't create or drop it |

The password never travels into queued job payloads: the tenant is re-read on the worker.

## Connections

Each tenant connection is registered as `tenant:<id>` on first use. At most
`TENANCY_DB_MAX_TENANT_CONNECTIONS` (100) stay registered; the least recently used idle one is
closed when another tenant needs a slot. Each has `TENANCY_DB_MAX_CONNECTIONS` (5) pooled
connections.
