//! The `filesystem` bootstrapper: disks rooted in the active tenant's own directory.
//!
//! Laravel Rust builds its disks once for the whole application, so a package can't re-root
//! `laravel::storage` itself. Instead, this module mirrors it: use `tenancy::storage` where you
//! would use `laravel::storage`, and files land in `<disk root>/tenant<id>/` while a tenant is
//! active, and in the disk's root in the central application:
//!
//! ```no_run
//! # async fn example() -> laravel::Result<()> {
//! // In tenant `acme`: storage/app/private/tenantacme/reports/monthly.csv
//! tenancy::storage::put("reports/monthly.csv", "name,total\n").await?;
//!
//! let avatar = tenancy::storage::disk("public")?.get("avatars/1.png").await?;
//! # Ok(()) }
//! ```
//!
//! Only local disks named in `TENANCY_FILESYSTEM_DISKS` (`local,public`) are scoped. Other disks,
//! such as S3, are returned unchanged; prefix their paths with [`path`] yourself. Public files of
//! a tenant are served by the tenant asset route (see
//! [`tenant_asset`](crate::features::assets::tenant_asset)).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};

use laravel::config::filesystems::{DiskConfig, LocalDisk};
use laravel::storage::{self, Disk};

use super::{Bootstrapper, BootstrapperKind};
use crate::config::TenancyConfig;

/// See the [module documentation](self). Its work happens in [`disk`], which reads the active
/// tenant, so it has nothing to set up per run.
#[derive(Debug, Clone, Copy, Default)]
pub struct FilesystemBootstrapper;

impl Bootstrapper for FilesystemBootstrapper {
    fn name(&self) -> &'static str {
        BootstrapperKind::Filesystem.as_str()
    }
}

/// Built tenant disks by disk name, tenant and root.
type Disks = Mutex<HashMap<(String, String, PathBuf), Disk>>;

fn built() -> &'static Disks {
    static BUILT: OnceLock<Disks> = OnceLock::new();
    BUILT.get_or_init(Mutex::default)
}

/// The disk named `name`, scoped to the active tenant.
///
/// # Errors
///
/// Fails when the disk isn't defined.
pub fn disk(name: &str) -> laravel::Result<Disk> {
    let Some(tenant) = crate::tenant::context::current() else {
        return storage::disk(name);
    };
    let app = laravel::config();
    let Some(config) = app.get::<TenancyConfig>() else {
        return storage::disk(name);
    };
    if !config.bootstraps(BootstrapperKind::Filesystem)
        || !config
            .filesystem_disks
            .iter()
            .any(|disk| disk.trim() == name)
    {
        return storage::disk(name);
    }
    let Some(DiskConfig::Local(local)) = app.filesystems.disks.get(name) else {
        return storage::disk(name);
    };

    let root = root_for(local, &config.filesystem_suffix_for(&tenant.id));
    let key = (
        name.to_owned(),
        tenant.id.clone(),
        app.app.base_path.join(&root),
    );
    if let Some(disk) = built()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
    {
        return Ok(disk.clone());
    }

    let mut scoped = LocalDisk::new(root);
    if local.public {
        scoped = scoped.public();
    }
    let disk = storage::build(scoped)?;
    built()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(key, disk.clone());
    Ok(disk)
}

/// The default disk, scoped to the active tenant.
///
/// # Errors
///
/// Fails when the default disk isn't defined.
pub fn default_disk() -> laravel::Result<Disk> {
    disk(&laravel::config().filesystems.default)
}

/// The root directory a tenant's files use on a local disk.
fn root_for(local: &LocalDisk, suffix: &str) -> PathBuf {
    local.root.join(suffix)
}

/// The directory of the active tenant's files on the local disk `name`, relative to the
/// application's base path, or `None` when the disk isn't scoped.
#[must_use]
pub fn root(name: &str) -> Option<PathBuf> {
    let tenant = crate::tenant::context::current()?;
    let app = laravel::config();
    let config = app.get::<TenancyConfig>()?;
    let Some(DiskConfig::Local(local)) = app.filesystems.disks.get(name) else {
        return None;
    };
    Some(root_for(local, &config.filesystem_suffix_for(&tenant.id)))
}

/// `path` prefixed with the active tenant's directory (`tenant<id>/path`), for disks this module
/// doesn't scope, such as S3. Unchanged in the central application.
#[must_use]
pub fn path(path: &str) -> String {
    let Some(tenant) = crate::tenant::context::current() else {
        return path.to_owned();
    };
    let suffix = laravel::config().get::<TenancyConfig>().map_or_else(
        || format!("tenant{}", tenant.id),
        |config| config.filesystem_suffix_for(&tenant.id),
    );
    format!("{suffix}/{}", path.trim_start_matches('/'))
}

/// Store `contents` at `path` on the default disk.
///
/// # Errors
///
/// Fails when the disk isn't defined or can't be written.
pub async fn put(path: &str, contents: impl storage::Contents) -> laravel::Result<()> {
    default_disk()?.put(path, contents).await
}

/// The contents of `path` on the default disk.
///
/// # Errors
///
/// Fails when the file doesn't exist or the disk can't be read.
pub async fn get(path: &str) -> laravel::Result<bytes::Bytes> {
    default_disk()?.get(path).await
}

/// Whether `path` exists on the default disk.
///
/// # Errors
///
/// Fails when the disk can't be read.
pub async fn exists(path: &str) -> laravel::Result<bool> {
    default_disk()?.exists(path).await
}

/// Delete `path` from the default disk.
///
/// # Errors
///
/// Fails when the disk can't be written.
pub async fn delete(path: &str) -> laravel::Result<()> {
    default_disk()?.delete(path).await
}
