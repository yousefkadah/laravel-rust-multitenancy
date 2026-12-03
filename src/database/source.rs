//! Rewriting the template connection's source into a tenant's: its database name and any
//! per-tenant credentials.

use laravel::config::database::Source;

use crate::error::TenancyError;
use crate::tenant::{Tenant, keys};

/// The template's URL with the tenant's database name and any per-tenant credentials.
pub(crate) fn with_database(
    source: &Source,
    name: &str,
    tenant: &Tenant,
) -> laravel::Result<Source> {
    match source {
        Source::Url(url) => {
            let mut parsed = parse_url(url)?;
            parsed.set_path(&format!("/{name}"));
            apply_credentials(&mut parsed, tenant)?;
            Ok(Source::Url(parsed.to_string()))
        }
        #[cfg(feature = "postgres")]
        Source::Postgres(options) => Ok(Source::Postgres(typed::postgres(
            options.clone().database(name),
            tenant,
        ))),
        #[cfg(feature = "mysql")]
        Source::MySql(options) => Ok(Source::MySql(typed::mysql(
            options.clone().database(name),
            tenant,
        ))),
        #[cfg(feature = "mysql")]
        Source::MariaDb(options) => Ok(Source::MariaDb(typed::mysql(
            options.clone().database(name),
            tenant,
        ))),
        _ => Err(TenancyError::UnsupportedDriver(
            "the template connection must be configured with a URL, or the package's \
             `postgres`/`mysql` feature enabled for typed options"
                .into(),
        )
        .into()),
    }
}

/// The template's URL with any per-tenant credentials, keeping its database.
pub(crate) fn with_credentials(source: &Source, tenant: &Tenant) -> laravel::Result<Source> {
    match source {
        Source::Url(url) => {
            let mut parsed = parse_url(url)?;
            apply_credentials(&mut parsed, tenant)?;
            Ok(Source::Url(parsed.to_string()))
        }
        other => Ok(other.clone()),
    }
}

fn parse_url(url: &str) -> laravel::Result<url::Url> {
    url::Url::parse(url).map_err(|error| {
        laravel::Error::msg(format!("the template connection's URL is invalid: {error}"))
    })
}

fn apply_credentials(url: &mut url::Url, tenant: &Tenant) -> laravel::Result<()> {
    let invalid = || laravel::Error::msg("the tenant's database credentials don't fit in a URL");
    if let Some(username) = tenant.get_str(keys::DB_USERNAME) {
        url.set_username(username).map_err(|()| invalid())?;
    }
    if let Some(password) = tenant.get_str(keys::DB_PASSWORD) {
        url.set_password(Some(password)).map_err(|()| invalid())?;
    }
    if let Some(host) = tenant.get_str(keys::DB_HOST) {
        let (host, port) = match host.rsplit_once(':') {
            Some((host, port)) if port.parse::<u16>().is_ok() => (host, port.parse().ok()),
            _ => (host, None),
        };
        url.set_host(Some(host)).map_err(|_| invalid())?;
        if port.is_some() {
            url.set_port(port).map_err(|()| invalid())?;
        }
    }
    Ok(())
}

#[cfg(any(feature = "postgres", feature = "mysql"))]
mod typed {
    use crate::tenant::{Tenant, keys};

    #[cfg(feature = "postgres")]
    pub fn postgres(
        mut options: laravel::db::sqlx::postgres::PgConnectOptions,
        tenant: &Tenant,
    ) -> laravel::db::sqlx::postgres::PgConnectOptions {
        if let Some(username) = tenant.get_str(keys::DB_USERNAME) {
            options = options.username(username);
        }
        if let Some(password) = tenant.get_str(keys::DB_PASSWORD) {
            options = options.password(password);
        }
        if let Some(host) = tenant.get_str(keys::DB_HOST) {
            options = options.host(host);
        }
        options
    }

    #[cfg(feature = "mysql")]
    pub fn mysql(
        mut options: laravel::db::sqlx::mysql::MySqlConnectOptions,
        tenant: &Tenant,
    ) -> laravel::db::sqlx::mysql::MySqlConnectOptions {
        if let Some(username) = tenant.get_str(keys::DB_USERNAME) {
            options = options.username(username);
        }
        if let Some(password) = tenant.get_str(keys::DB_PASSWORD) {
            options = options.password(password);
        }
        if let Some(host) = tenant.get_str(keys::DB_HOST) {
            options = options.host(host);
        }
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_get_the_tenant_database_and_credentials() {
        let mut tenant = Tenant::new("acme");
        let source =
            Source::Url("postgres://app:secret@db.internal:5432/central?sslmode=prefer".into());
        let Source::Url(url) = with_database(&source, "tenantacme", &tenant).unwrap() else {
            panic!("expected a URL");
        };
        assert_eq!(
            url,
            "postgres://app:secret@db.internal:5432/tenantacme?sslmode=prefer"
        );

        tenant
            .set(keys::DB_USERNAME, "acme_user")
            .set(keys::DB_PASSWORD, "p@ss")
            .set(keys::DB_HOST, "acme-db.internal:6432");
        let Source::Url(url) = with_database(&source, "tenantacme", &tenant).unwrap() else {
            panic!("expected a URL");
        };
        assert_eq!(
            url,
            "postgres://acme_user:p%40ss@acme-db.internal:6432/tenantacme?sslmode=prefer"
        );
    }
}
