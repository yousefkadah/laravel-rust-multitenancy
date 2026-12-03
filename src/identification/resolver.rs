//! The [`Resolver`] trait and the registry that picks one per strategy.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use laravel::http::Request;

use super::{
    CachedResolver, DomainOrSubdomainResolver, DomainResolver, IdentificationStrategy,
    OriginResolver, PathResolver, RequestDataResolver, SubdomainResolver,
};
use crate::config::TenancyConfig;
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// Finds the tenant a request belongs to, in two steps:
///
/// 1. [`identifier`](Self::identifier) reads what the request names, such as its host or a
///    header. `None` means the request is for the central application.
/// 2. [`resolve`](Self::resolve) looks that identifier up. `None` means no tenant has it, which
///    answers `404`.
///
/// Splitting the steps lets [`CachedResolver`] remember lookups by identifier for any resolver.
/// Replace a built-in resolver with
/// [`TenancyServiceProvider::resolver`](crate::TenancyServiceProvider::resolver):
///
/// ```no_run
/// use futures_util::future::BoxFuture;
/// use laravel::http::Request;
/// use tenancy::identification::Resolver;
/// use tenancy::{Tenancy, TenancyConfig, Tenant};
///
/// /// Request data, but from an API key header.
/// struct ApiKeyResolver;
///
/// impl Resolver for ApiKeyResolver {
///     fn identifier(&self, request: &Request, _config: &TenancyConfig) -> Option<String> {
///         request.header("x-api-key").map(str::to_owned)
///     }
///
///     fn resolve<'a>(
///         &'a self,
///         tenancy: &'a Tenancy,
///         key: &'a str,
///     ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
///         Box::pin(async move {
///             let tenants = tenancy.all().await?;
///             Ok(tenants.into_iter().find(|tenant| tenant.get_str("api_key") == Some(key)))
///         })
///     }
/// }
/// ```
pub trait Resolver: Send + Sync + 'static {
    /// What the request names, or `None` for a central request.
    fn identifier(&self, request: &Request, config: &TenancyConfig) -> Option<String>;

    /// The tenant `identifier` names, if any.
    fn resolve<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        identifier: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>>;

    /// Forget anything remembered. Called after every change to tenants and domains.
    fn flush(&self) {}
}

impl<R: Resolver + ?Sized> Resolver for Arc<R> {
    fn identifier(&self, request: &Request, config: &TenancyConfig) -> Option<String> {
        (**self).identifier(request, config)
    }

    fn resolve<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        identifier: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        (**self).resolve(tenancy, identifier)
    }

    fn flush(&self) {
        (**self).flush();
    }
}

/// The resolvers by strategy.
#[derive(Clone, Default)]
pub struct ResolverRegistry {
    resolvers: BTreeMap<IdentificationStrategy, Arc<dyn Resolver>>,
}

impl std::fmt::Debug for ResolverRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.resolvers.keys()).finish()
    }
}

impl ResolverRegistry {
    /// The built-in resolver of every strategy.
    #[must_use]
    pub fn with_defaults() -> Self {
        let mut registry = Self::default();
        registry
            .register(IdentificationStrategy::Domain, DomainResolver)
            .register(IdentificationStrategy::Subdomain, SubdomainResolver)
            .register(
                IdentificationStrategy::DomainOrSubdomain,
                DomainOrSubdomainResolver,
            )
            .register(IdentificationStrategy::Path, PathResolver)
            .register(IdentificationStrategy::RequestData, RequestDataResolver)
            .register(IdentificationStrategy::Origin, OriginResolver);
        registry
    }

    /// Use `resolver` for `strategy`, replacing the one registered before.
    pub fn register(
        &mut self,
        strategy: IdentificationStrategy,
        resolver: impl Resolver,
    ) -> &mut Self {
        self.insert(strategy, Arc::new(resolver))
    }

    /// [`register`](Self::register) a shared resolver.
    pub fn insert(
        &mut self,
        strategy: IdentificationStrategy,
        resolver: Arc<dyn Resolver>,
    ) -> &mut Self {
        self.resolvers.insert(strategy, resolver);
        self
    }

    /// Wrap every resolver in a [`CachedResolver`] that remembers lookups for `ttl`. A zero
    /// `ttl` leaves them unwrapped.
    #[must_use]
    pub fn cached(self, ttl: Duration) -> Self {
        if ttl.is_zero() {
            return self;
        }
        let resolvers = self
            .resolvers
            .into_iter()
            .map(|(strategy, resolver)| {
                let cached: Arc<dyn Resolver> = Arc::new(CachedResolver::new(resolver, ttl));
                (strategy, cached)
            })
            .collect();
        Self { resolvers }
    }

    /// The resolver for `strategy`.
    #[must_use]
    pub fn get(&self, strategy: IdentificationStrategy) -> Option<&Arc<dyn Resolver>> {
        self.resolvers.get(&strategy)
    }

    /// Forget what every resolver remembered.
    pub fn flush(&self) {
        for resolver in self.resolvers.values() {
            resolver.flush();
        }
    }
}
