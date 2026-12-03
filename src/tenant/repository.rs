//! Where tenants and domains are stored: the [`TenantRepository`] trait and its default, the
//! central database.

use std::sync::Arc;

use futures_util::future::BoxFuture;
use laravel::db::{self, AnyConnection};
use serde_json::Value;

use super::model::now;
use super::{Domain, Tenant, validate_id};

/// Loads and saves tenants and their domains.
///
/// The default, [`DatabaseTenantRepository`], uses the central `tenants` and `domains` tables.
/// Wrap it in a [`CachedTenantRepository`](super::CachedTenantRepository) to keep lookups in
/// memory, or implement the trait to keep tenants somewhere else entirely, and register it with
/// [`TenancyServiceProvider::repository`](crate::TenancyServiceProvider::repository).
///
/// A repository only stores: the [`Tenancy`](crate::Tenancy) service validates IDs and domains,
/// refuses duplicates and dispatches the events.
pub trait TenantRepository: Send + Sync + 'static {
    /// The tenant with the ID, pending tenants included.
    fn find<'a>(&'a self, id: &'a str) -> BoxFuture<'a, laravel::Result<Option<Tenant>>>;

    /// Every tenant, pending ones included, oldest first.
    fn all(&self) -> BoxFuture<'_, laravel::Result<Vec<Tenant>>>;

    /// The tenant a stored domain (a hostname or a subdomain label) belongs to.
    fn find_by_domain<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>>;

    /// The stored domain, whoever it belongs to.
    fn find_domain<'a>(&'a self, domain: &'a str)
    -> BoxFuture<'a, laravel::Result<Option<Domain>>>;

    /// The domains of one tenant, or of every tenant when `tenant_id` is `None`.
    fn domains<'a>(
        &'a self,
        tenant_id: Option<&'a str>,
    ) -> BoxFuture<'a, laravel::Result<Vec<Domain>>>;

    /// Store a new tenant with its (normalized, checked) domains, atomically where the store
    /// allows. Returns the stored domains.
    fn insert<'a>(
        &'a self,
        tenant: &'a Tenant,
        domains: &'a [String],
    ) -> BoxFuture<'a, laravel::Result<Vec<Domain>>>;

    /// Save a tenant's attributes. Returns `false` when it doesn't exist.
    fn update<'a>(&'a self, tenant: &'a Tenant) -> BoxFuture<'a, laravel::Result<bool>>;

    /// Delete a tenant and its domains. Returns the domains that were deleted.
    fn delete<'a>(&'a self, tenant_id: &'a str) -> BoxFuture<'a, laravel::Result<Vec<Domain>>>;

    /// Add a (normalized, checked) domain to a tenant.
    fn add_domain<'a>(
        &'a self,
        tenant_id: &'a str,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Domain>>;

    /// Remove a domain. Returns it when it existed.
    fn remove_domain<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Domain>>>;

    /// Forget anything kept in memory. Called after every change the service makes.
    fn flush(&self) {}
}

impl<R: TenantRepository + ?Sized> TenantRepository for Arc<R> {
    fn find<'a>(&'a self, id: &'a str) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        (**self).find(id)
    }

    fn all(&self) -> BoxFuture<'_, laravel::Result<Vec<Tenant>>> {
        (**self).all()
    }

    fn find_by_domain<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        (**self).find_by_domain(domain)
    }

    fn find_domain<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Domain>>> {
        (**self).find_domain(domain)
    }

    fn domains<'a>(
        &'a self,
        tenant_id: Option<&'a str>,
    ) -> BoxFuture<'a, laravel::Result<Vec<Domain>>> {
        (**self).domains(tenant_id)
    }

    fn insert<'a>(
        &'a self,
        tenant: &'a Tenant,
        domains: &'a [String],
    ) -> BoxFuture<'a, laravel::Result<Vec<Domain>>> {
        (**self).insert(tenant, domains)
    }

    fn update<'a>(&'a self, tenant: &'a Tenant) -> BoxFuture<'a, laravel::Result<bool>> {
        (**self).update(tenant)
    }

    fn delete<'a>(&'a self, tenant_id: &'a str) -> BoxFuture<'a, laravel::Result<Vec<Domain>>> {
        (**self).delete(tenant_id)
    }

    fn add_domain<'a>(
        &'a self,
        tenant_id: &'a str,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Domain>> {
        (**self).add_domain(tenant_id, domain)
    }

    fn remove_domain<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Domain>>> {
        (**self).remove_domain(domain)
    }

    fn flush(&self) {
        (**self).flush();
    }
}

/// The default repository: the `tenants` and `domains` tables of a central connection.
#[derive(Debug, Clone)]
pub struct DatabaseTenantRepository {
    connection: String,
}

impl DatabaseTenantRepository {
    /// Use the tables on the named connection.
    #[must_use]
    pub fn new(connection: impl Into<String>) -> Self {
        Self {
            connection: connection.into(),
        }
    }

    /// The connection the tables are on.
    #[must_use]
    pub fn connection(&self) -> &str {
        &self.connection
    }

    fn db(&self) -> laravel::Result<AnyConnection> {
        db::connection(&self.connection)
    }

    async fn insert_domain(
        central: &AnyConnection,
        tenant_id: &str,
        domain: &str,
    ) -> laravel::Result<Domain> {
        let now = now();
        db::query!(
            central,
            "INSERT INTO domains (domain, tenant_id, created_at, updated_at) VALUES ({domain}, {tenant_id}, {now}, {now})"
        )
        .insert()
        .await?;
        db::query!(
            central,
            "SELECT id, domain, tenant_id FROM domains WHERE domain = {domain}"
        )
        .use_write_connection()
        .select_one_as::<Domain>()
        .await?
        .ok_or_else(|| laravel::Error::msg(format!("the domain `{domain}` wasn't stored")))
    }
}

impl TenantRepository for DatabaseTenantRepository {
    fn find<'a>(&'a self, id: &'a str) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        Box::pin(async move {
            if validate_id(id).is_err() {
                return Ok(None);
            }
            let central = self.db()?;
            let row = db::query!(
                central,
                "SELECT id, data, created_at, updated_at FROM tenants WHERE id = {id}"
            )
            .use_write_connection()
            .select_one()
            .await?;
            row.as_ref().map(Tenant::from_row).transpose()
        })
    }

    fn all(&self) -> BoxFuture<'_, laravel::Result<Vec<Tenant>>> {
        Box::pin(async move {
            let central = self.db()?;
            let rows = db::query!(
                central,
                "SELECT id, data, created_at, updated_at FROM tenants ORDER BY created_at, id"
            )
            .use_write_connection()
            .select()
            .await?;
            rows.iter().map(Tenant::from_row).collect()
        })
    }

    fn find_by_domain<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Tenant>>> {
        Box::pin(async move {
            let central = self.db()?;
            let row = db::query!(
                central,
                "SELECT tenants.id, tenants.data, tenants.created_at, tenants.updated_at FROM domains \
                 INNER JOIN tenants ON tenants.id = domains.tenant_id WHERE domains.domain = {domain}"
            )
            .select_one()
            .await?;
            row.as_ref().map(Tenant::from_row).transpose()
        })
    }

    fn find_domain<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Domain>>> {
        Box::pin(async move {
            let central = self.db()?;
            db::query!(
                central,
                "SELECT id, domain, tenant_id FROM domains WHERE domain = {domain}"
            )
            .use_write_connection()
            .select_one_as::<Domain>()
            .await
        })
    }

    fn domains<'a>(
        &'a self,
        tenant_id: Option<&'a str>,
    ) -> BoxFuture<'a, laravel::Result<Vec<Domain>>> {
        Box::pin(async move {
            let central = self.db()?;
            match tenant_id {
                Some(tenant_id) => {
                    db::query!(
                        central,
                        "SELECT id, domain, tenant_id FROM domains WHERE tenant_id = {tenant_id} ORDER BY id"
                    )
                    .use_write_connection()
                    .select_as::<Domain>()
                    .await
                }
                None => {
                    db::query!(
                        central,
                        "SELECT id, domain, tenant_id FROM domains ORDER BY tenant_id, id"
                    )
                    .use_write_connection()
                    .select_as::<Domain>()
                    .await
                }
            }
        })
    }

    fn insert<'a>(
        &'a self,
        tenant: &'a Tenant,
        domains: &'a [String],
    ) -> BoxFuture<'a, laravel::Result<Vec<Domain>>> {
        Box::pin(async move {
            let central = self.db()?;
            let created = tenant.created_at.unwrap_or_else(now);
            let updated = tenant.updated_at.unwrap_or(created);
            central
                .transaction(async |_| {
                    let (id, data) = (&tenant.id, Value::Object(tenant.data.clone()));
                    db::query!(
                        central,
                        "INSERT INTO tenants (id, data, created_at, updated_at) VALUES ({id}, {data}, {created}, {updated})"
                    )
                    .insert()
                    .await?;
                    let mut stored = Vec::with_capacity(domains.len());
                    for domain in domains {
                        stored.push(Self::insert_domain(&central, id, domain).await?);
                    }
                    Ok(stored)
                })
                .await
        })
    }

    fn update<'a>(&'a self, tenant: &'a Tenant) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            let central = self.db()?;
            let (id, data) = (&tenant.id, Value::Object(tenant.data.clone()));
            let now = tenant.updated_at.unwrap_or_else(now);
            let updated = db::query!(
                central,
                "UPDATE tenants SET data = {data}, updated_at = {now} WHERE id = {id}"
            )
            .update()
            .await?;
            Ok(updated > 0)
        })
    }

    fn delete<'a>(&'a self, tenant_id: &'a str) -> BoxFuture<'a, laravel::Result<Vec<Domain>>> {
        Box::pin(async move {
            let domains = self.domains(Some(tenant_id)).await?;
            let central = self.db()?;
            central
                .transaction(async |_| {
                    db::query!(central, "DELETE FROM domains WHERE tenant_id = {tenant_id}")
                        .delete()
                        .await?;
                    db::query!(central, "DELETE FROM tenants WHERE id = {tenant_id}")
                        .delete()
                        .await?;
                    Ok(())
                })
                .await?;
            Ok(domains)
        })
    }

    fn add_domain<'a>(
        &'a self,
        tenant_id: &'a str,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Domain>> {
        Box::pin(async move { Self::insert_domain(&self.db()?, tenant_id, domain).await })
    }

    fn remove_domain<'a>(
        &'a self,
        domain: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<Domain>>> {
        Box::pin(async move {
            let Some(found) = self.find_domain(domain).await? else {
                return Ok(None);
            };
            let central = self.db()?;
            db::query!(central, "DELETE FROM domains WHERE domain = {domain}")
                .delete()
                .await?;
            Ok(Some(found))
        })
    }
}
