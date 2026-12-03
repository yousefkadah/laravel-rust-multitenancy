//! SQLite: a database file per tenant.

use std::path::{Path, PathBuf};

use futures_util::future::BoxFuture;
use laravel::config::database::Source;

use super::{DatabaseManager, TenantDatabase};
use crate::config::TenancyConfig;
use crate::error::TenancyError;
use crate::tenant::Tenant;

/// Keeps each tenant in its own SQLite file: `<directory>/<prefix><id><suffix>`, `.sqlite` by
/// default. The directory is `TENANCY_SQLITE_DIRECTORY`, else the central database's.
#[derive(Debug, Clone, Copy, Default)]
pub struct SqliteDatabaseManager;

impl DatabaseManager for SqliteDatabaseManager {
    fn default_suffix(&self) -> &'static str {
        ".sqlite"
    }

    fn names_are_files(&self) -> bool {
        true
    }

    fn prepare(
        &self,
        database: &mut TenantDatabase,
        _tenant: &Tenant,
        config: &TenancyConfig,
    ) -> laravel::Result<()> {
        let file = directory(&database.config.source, config).join(&database.name);
        database.config.source = Source::Url(format!("sqlite://{}?mode=rwc", file.display()));
        database.path = Some(file);
        Ok(())
    }

    fn exists<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move { Ok(file(database)?.exists()) })
    }

    fn create<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let path = file(database)?;
            if let Some(parent) = path.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .await
                .map_err(|error| match error.kind() {
                    std::io::ErrorKind::AlreadyExists => {
                        TenancyError::DatabaseAlreadyExists(database.name.clone()).into()
                    }
                    _ => laravel::Error::msg(format!(
                        "the tenant database `{}` couldn't be created: {error}",
                        path.display()
                    )),
                })?;
            Ok(())
        })
    }

    fn delete<'a>(&'a self, database: &'a TenantDatabase) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let path = file(database)?;
            for file in [
                path.clone(),
                with_extra_extension(&path, "-wal"),
                with_extra_extension(&path, "-shm"),
            ] {
                match tokio::fs::remove_file(&file).await {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error.into()),
                }
            }
            Ok(())
        })
    }
}

/// The tenant's file, resolved against the application's base path.
fn file(database: &TenantDatabase) -> laravel::Result<PathBuf> {
    let path = database.path.as_ref().ok_or_else(|| {
        laravel::Error::msg(format!(
            "the SQLite tenant database `{}` has no file",
            database.name
        ))
    })?;
    Ok(absolute(path))
}

/// Where SQLite tenant databases live: `TENANCY_SQLITE_DIRECTORY`, else the central database's
/// directory, else `database/`.
fn directory(source: &Source, config: &TenancyConfig) -> PathBuf {
    if !config.sqlite_directory.is_empty() {
        return PathBuf::from(&config.sqlite_directory);
    }
    let Source::Url(url) = source else {
        return PathBuf::from("database");
    };
    let path = url
        .strip_prefix("sqlite://")
        .or_else(|| url.strip_prefix("sqlite:"))
        .unwrap_or(url);
    let path = path.split('?').next().unwrap_or_default();
    if path.is_empty() || path.contains(":memory:") {
        return PathBuf::from("database");
    }
    Path::new(path)
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// `path` resolved against the application's base path, as Laravel resolves SQLite URLs.
fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    if laravel::context::Context::current().is_some() {
        return laravel::config().app.base_path.join(path);
    }
    path.to_path_buf()
}

fn with_extra_extension(path: &Path, extra: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(extra);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_tenants_live_next_to_the_central_database() {
        let config = TenancyConfig::default();
        let dir = directory(
            &Source::Url("sqlite://storage/app/database.sqlite?mode=rwc".into()),
            &config,
        );
        assert_eq!(dir, PathBuf::from("storage/app"));
        let dir = directory(&Source::Url("sqlite::memory:".into()), &config);
        assert_eq!(dir, PathBuf::from("database"));
    }
}
