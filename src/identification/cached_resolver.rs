//! A decorator that remembers any resolver's lookups.

use std::time::Duration;

use futures_util::future::BoxFuture;
use laravel::http::Request;

use super::Resolver;
use crate::config::TenancyConfig;
use crate::support::TtlCache;
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// Wraps any [`Resolver`] and remembers what each identifier resolved to, including "no
/// tenant", for a while. `TENANCY_RESOLVER_CACHE_TTL` above `0` wraps every resolver in one.
///
/// Creating, updating and deleting tenants and domains through the
/// [`Tenancy`] service forgets every lookup, in this process. Other processes keep theirs until
/// the TTL passes.
#[derive(Debug)]
pub struct CachedResolver<R> {
    inner: R,
    lookups: TtlCache<Option<Tenant>>,
}

impl<R: Resolver> CachedResolver<R> {
    /// Remember `inner`'s lookups for `ttl`.
    #[must_use]
    pub fn new(inner: R, ttl: Duration) -> Self {
        Self {
            inner,
            lookups: TtlCache::new(ttl),
        }
    }

    /// The wrapped resolver.
    pub const fn inner(&self) -> &R {
        &self.inner
    }
}

impl<R: Resolver> Resolver for CachedResolver<R> {
    fn identifier(&self, request: &Request, config: &TenancyConfig) -> Option<String> {
        self.inner.identifier(request, config)
    }

    fn resolve<'a>(
        &'a self,
        tenancy: &'a Tenancy,
        identifier: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        Box::pin(async move {
            if let Some(found) = self.lookups.get(identifier) {
                return Ok(found);
            }
            let found = self.inner.resolve(tenancy, identifier).await?;
            self.lookups.put(identifier.to_owned(), found.clone());
            Ok(found)
        })
    }

    fn flush(&self) {
        self.lookups.clear();
        self.inner.flush();
    }
}
