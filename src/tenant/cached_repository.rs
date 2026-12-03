//! A decorator that keeps a repository's lookups in memory.

use std::time::Duration;

use futures_util::future::BoxFuture;

use super::{Domain, Tenant, TenantRepository};
use crate::support::TtlCache;

/// Wraps any [`TenantRepository`] and remembers `find` and `find_by_domain` results for a while.
/// Every write through it, and every change the [`Tenancy`](crate::Tenancy) service makes,
/// forgets them, in this process.
///
/// ```no_run
/// use std::time::Duration;
/// use tenancy::tenant::{CachedTenantRepository, DatabaseTenantRepository};
///
/// tenancy::TenancyServiceProvider::new().repository(|central| {
///     CachedTenantRepository::new(DatabaseTenantRepository::new(central), Duration::from_secs(30))
/// });
/// ```
///
/// Other processes don't see the forgetting, so a deleted tenant may still resolve elsewhere
/// until the TTL passes: keep it short.
#[derive(Debug)]
pub struct CachedTenantRepository<R> {
    inner: R,
    tenants: TtlCache<Option<Tenant>>,
}

impl<R: TenantRepository> CachedTenantRepository<R> {
    /// Cache `inner`'s lookups for `ttl`.
    #[must_use]
    pub fn new(inner: R, ttl: Duration) -> Self {
        Self {
            inner,
            tenants: TtlCache::new(ttl),
        }
    }

    /// The wrapped repository.
    pub const fn inner(&self) -> &R {
        &self.inner
    }

    async fn remembered(
        &self,
        key: String,
        load: BoxFuture<'_, laravel::Result<Option<Tenant>>>,
    ) -> laravel::Result<Option<Tenant>> {
        if let Some(found) = self.tenants.get(&key) {
            return Ok(found);
        }
        let found = load.await?;
        self.tenants.put(key, found.clone());
        Ok(found)
    }

    async fn forgetting<T>(&self, write: BoxFuture<'_, laravel::Result<T>>) -> laravel::Result<T> {
        let result = write.await;
        self.flush();
        result
    }
}

impl<R: TenantRepository> TenantRepository for CachedTenantRepository<R> {
    fn find<'a>(&'a self, id: &'a str) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        Box::pin(self.remembered(format!("id:{id}"), self.inner.find(id)))
    }

    fn all(&self) -> BoxFuture<'_, laravel::Result<Vec<Tenant>>> {
        self.inner.all()
    }

    fn find_by_domain<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        Box::pin(self.remembered(
            format!("domain:{domain}"),
            self.inner.find_by_domain(domain),
        ))
    }

    fn find_domain<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Domain>>> {
        self.inner.find_domain(domain)
    }

    fn domains<'a>(
        &'a self,
        tenant_id: Option<&'a str>,
    ) -> BoxFuture<'a, laravel::Result<Vec<Domain>>> {
        self.inner.domains(tenant_id)
    }

    fn insert<'a>(
        &'a self,
        tenant: &'a Tenant,
        domains: &'a [String],
    ) -> BoxFuture<'a, laravel::Result<Vec<Domain>>> {
        Box::pin(self.forgetting(self.inner.insert(tenant, domains)))
    }

    fn update<'a>(&'a self, tenant: &'a Tenant) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(self.forgetting(self.inner.update(tenant)))
    }

    fn delete<'a>(&'a self, tenant_id: &'a str) -> BoxFuture<'a, laravel::Result<Vec<Domain>>> {
        Box::pin(self.forgetting(self.inner.delete(tenant_id)))
    }

    fn add_domain<'a>(
        &'a self,
        tenant_id: &'a str,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Domain>> {
        Box::pin(self.forgetting(self.inner.add_domain(tenant_id, domain)))
    }

    fn remove_domain<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Domain>>> {
        Box::pin(self.forgetting(self.inner.remove_domain(domain)))
    }

    fn flush(&self) {
        self.tenants.clear();
        self.inner.flush();
    }
}
