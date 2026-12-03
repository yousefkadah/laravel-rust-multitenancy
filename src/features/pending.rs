//! The pending pool: tenants created ahead of time, with their databases ready, so a sign-up
//! takes one instead of waiting for a database (`tenants:pending-create`,
//! `tenants:pending-clear`, [`NewTenant::new`](crate::NewTenant::new)).

use std::time::Duration;

use laravel::event;
use serde_json::{Map, Value};

use crate::error::TenancyError;
use crate::events::{DomainCreated, PendingTenantCreated, PendingTenantPulled};
use crate::tenancy::Tenancy;
use crate::tenant::{Tenant, keys, normalize_domain, now, validate_domain};

impl Tenancy {
    /// Create `count` tenants into the pending pool, with their databases ready, so later sign-ups
    /// take one instead of waiting for a database.
    ///
    /// # Errors
    ///
    /// Fails when creating a tenant fails.
    pub async fn create_pending(&self, count: usize) -> laravel::Result<Vec<Tenant>> {
        let mut created = Vec::with_capacity(count);
        for _ in 0..count {
            let mut data = Map::new();
            data.insert(
                keys::PENDING_SINCE.to_owned(),
                Value::String(now().to_string()),
            );
            let tenant = self.store(None, data, &[]).await?;
            if let Err(error) = self.set_up(&tenant).await {
                let _ = self.remove(&tenant).await;
                return Err(error);
            }
            event::dispatch(PendingTenantCreated {
                tenant: tenant.clone(),
            })
            .await?;
            created.push(tenant);
        }
        Ok(created)
    }

    /// Take the oldest tenant from the pending pool, give it `data` and `domains`, and return it.
    /// Returns `None` when the pool is empty.
    ///
    /// A cache lock makes sure two sign-ups never take the same tenant.
    ///
    /// # Errors
    ///
    /// Fails when a domain is taken or the central database can't be written.
    pub async fn pull_pending(
        &self,
        data: Map<String, Value>,
        domains: &[String],
    ) -> laravel::Result<Option<Tenant>> {
        let domains: Vec<String> = domains
            .iter()
            .map(|domain| normalize_domain(domain))
            .collect();
        for domain in &domains {
            validate_domain(domain)?;
            if self.repository().find_domain(domain).await?.is_some() {
                return Err(TenancyError::DomainTaken(domain.clone()).into());
            }
        }

        for candidate in self.pending().await? {
            let lock = laravel::cache::lock(
                &format!("tenancy:pending:{}", candidate.id),
                Duration::from_secs(30),
            )?;
            if !lock.acquire().await? {
                continue;
            }
            let claimed = async {
                let Some(mut tenant) = self.find(&candidate.id).await? else {
                    return Ok(None);
                };
                if !tenant.is_pending() {
                    return Ok(None);
                }
                tenant.forget(keys::PENDING_SINCE);
                tenant.data.extend(data.clone());
                let tenant = self.update(&tenant).await?;
                for domain in &domains {
                    let created = self.repository().add_domain(&tenant.id, domain).await?;
                    event::dispatch(DomainCreated { domain: created }).await?;
                }
                self.forget_lookups();
                event::dispatch(PendingTenantPulled {
                    tenant: tenant.clone(),
                })
                .await?;
                Ok::<_, laravel::Error>(Some(tenant))
            }
            .await;
            let _ = lock.release().await;
            if let Some(tenant) = claimed? {
                return Ok(Some(tenant));
            }
        }
        Ok(None)
    }

    /// Delete every tenant in the pending pool, with their databases. Returns how many.
    ///
    /// # Errors
    ///
    /// Fails when deleting a tenant fails.
    pub async fn clear_pending(&self) -> laravel::Result<usize> {
        let pending = self.pending().await?;
        for tenant in &pending {
            self.delete(&tenant.id).await?;
        }
        Ok(pending.len())
    }
}
