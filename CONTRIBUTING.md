# Contributing

Thanks for helping! This is a community package for Laravel Rust, not an official Laravel project.

## Development

```shell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
```

Read [ARCHITECTURE.md](ARCHITECTURE.md) first: it maps each folder to its extension point and
explains how to add a resolver, bootstrapper, database manager, lifecycle job, command or feature
(one file, one registration). Tests are split by concern in `tests/`, with shared setup in
`tests/common/mod.rs`.

The integration tests for PostgreSQL and MySQL run when these are set:

```shell
docker run -d --name tenancy-pg -e POSTGRES_PASSWORD=secret -p 5432:5432 postgres:17
docker run -d --name tenancy-mysql -e MYSQL_ROOT_PASSWORD=secret -p 3306:3306 mysql:8.4
TENANCY_TEST_POSTGRES_URL=postgres://postgres:secret@127.0.0.1:5432/postgres \
TENANCY_TEST_MYSQL_URL=mysql://root:secret@127.0.0.1:3306/mysql \
cargo test --all-features --test integration_postgres_mysql
```

The documentation site lives in `docs/`:

```shell
npm ci
npm run docs:dev
```

## Guidelines

- Keep the cross-language contract identical to
  [laravel-go-multitenancy](https://github.com/yousefkadah/laravel-go-multitenancy): the central
  schema, `TENANCY_*` names and defaults, command names and event names.
- Never put unvalidated input into SQL or paths: tenant IDs and database names go through
  `tenant::validate_id` / `database::validate_database_name`, and identifiers are quoted with
  `DatabaseDriver::quote`.
- Add a test for every behavior change, and update `CHANGELOG.md` and the docs.
