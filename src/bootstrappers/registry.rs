use std::collections::BTreeMap;
use std::sync::Arc;

use super::cache::CacheBootstrapper;
use super::database::DatabaseBootstrapper;
use super::filesystem::FilesystemBootstrapper;
use super::log::LogBootstrapper;
use super::queue::QueueBootstrapper;
use super::redis::RedisBootstrapper;
use super::session::SessionBootstrapper;
use super::url::UrlBootstrapper;
use super::{Bootstrapper, BootstrapperKind};
use crate::config::TenancyConfig;

/// The bootstrappers: one per [`BootstrapperKind`], plus the application's own.
#[derive(Clone, Default)]
pub struct BootstrapperRegistry {
    built_in: BTreeMap<BootstrapperKind, Arc<dyn Bootstrapper>>,
    custom: Vec<Arc<dyn Bootstrapper>>,
}

impl std::fmt::Debug for BootstrapperRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BootstrapperRegistry")
            .field("built_in", &self.built_in.keys().collect::<Vec<_>>())
            .field(
                "custom",
                &self.custom.iter().map(|b| b.name()).collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl BootstrapperRegistry {
    /// The built-in bootstrapper of every kind.
    #[must_use]
    pub fn with_defaults() -> Self {
        let mut registry = Self::default();
        registry
            .register(BootstrapperKind::Database, DatabaseBootstrapper)
            .register(BootstrapperKind::Cache, CacheBootstrapper)
            .register(BootstrapperKind::Filesystem, FilesystemBootstrapper)
            .register(BootstrapperKind::Queue, QueueBootstrapper)
            .register(BootstrapperKind::Session, SessionBootstrapper)
            .register(BootstrapperKind::Redis, RedisBootstrapper)
            .register(BootstrapperKind::Log, LogBootstrapper)
            .register(BootstrapperKind::Url, UrlBootstrapper);
        registry
    }

    /// Use `bootstrapper` for `kind`, replacing the built-in one. It runs when `kind` is in
    /// `TENANCY_BOOTSTRAPPERS`.
    pub fn register(
        &mut self,
        kind: BootstrapperKind,
        bootstrapper: impl Bootstrapper,
    ) -> &mut Self {
        self.built_in.insert(kind, Arc::new(bootstrapper));
        self
    }

    /// Add a bootstrapper of the application's own. It always runs, after the enabled
    /// built-in ones, in the order added.
    pub fn add(&mut self, bootstrapper: impl Bootstrapper) -> &mut Self {
        self.custom.push(Arc::new(bootstrapper));
        self
    }

    /// The bootstrapper for `kind`.
    #[must_use]
    pub fn get(&self, kind: BootstrapperKind) -> Option<&Arc<dyn Bootstrapper>> {
        self.built_in.get(&kind)
    }

    /// The bootstrappers `config` enables, in the order they run: the built-in kinds named in
    /// `TENANCY_BOOTSTRAPPERS` in [`BootstrapperKind`] order, then the application's own.
    /// Unknown names are skipped; [`TenancyConfig::validate`] reports them.
    #[must_use]
    pub fn enabled(&self, config: &TenancyConfig) -> Vec<Arc<dyn Bootstrapper>> {
        let kinds = config.bootstrapper_kinds().unwrap_or_else(|_| {
            BootstrapperKind::ALL
                .iter()
                .copied()
                .filter(|kind| config.bootstraps(*kind))
                .collect()
        });
        kinds
            .into_iter()
            .filter_map(|kind| self.built_in.get(&kind).cloned())
            .chain(self.custom.iter().cloned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_configured_kinds_run_in_order_then_custom_ones() {
        struct Custom;
        impl Bootstrapper for Custom {
            fn name(&self) -> &'static str {
                "custom"
            }
        }

        let mut registry = BootstrapperRegistry::with_defaults();
        registry.add(Custom);
        let config = TenancyConfig {
            bootstrappers: vec!["queue".into(), "log".into(), "database".into()],
            ..TenancyConfig::default()
        };
        let names: Vec<_> = registry.enabled(&config).iter().map(|b| b.name()).collect();
        assert_eq!(names, ["database", "queue", "log", "custom"]);
    }
}
