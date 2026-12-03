use std::sync::Arc;

use super::{
    CreateDatabase, DeleteDatabase, DeleteDomains, LifecycleJob, MigrateDatabase, SeedDatabase,
};
use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// An ordered list of [`LifecycleJob`]s that runs for one tenant.
#[derive(Clone, Default)]
pub struct Pipeline {
    jobs: Vec<Arc<dyn LifecycleJob>>,
}

impl std::fmt::Debug for Pipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.jobs.iter().map(|job| job.name()))
            .finish()
    }
}

impl Pipeline {
    /// What runs after a tenant is stored: create its database, migrate it, seed it.
    #[must_use]
    pub fn create() -> Self {
        let mut pipeline = Self::default();
        pipeline
            .push(CreateDatabase)
            .push(MigrateDatabase)
            .push(SeedDatabase);
        pipeline
    }

    /// What runs before a tenant's row is deleted: drop its database, delete its domains.
    #[must_use]
    pub fn delete() -> Self {
        let mut pipeline = Self::default();
        pipeline.push(DeleteDatabase).push(DeleteDomains);
        pipeline
    }

    /// Add a job at the end.
    pub fn push(&mut self, job: impl LifecycleJob) -> &mut Self {
        self.jobs.push(Arc::new(job));
        self
    }

    /// [`push`](Self::push) a shared job.
    pub fn push_shared(&mut self, job: Arc<dyn LifecycleJob>) -> &mut Self {
        self.jobs.push(job);
        self
    }

    /// The jobs' names, in order.
    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.jobs.iter().map(|job| job.name())
    }

    /// Run every job that should run for `tenant`, in order, stopping at the first error.
    ///
    /// # Errors
    ///
    /// Returns the failing job's error, naming the job.
    pub async fn run(&self, tenancy: &Tenancy, tenant: &Tenant) -> laravel::Result<()> {
        for job in &self.jobs {
            if !job.should_run(tenant, tenancy.config()) {
                continue;
            }
            job.run(tenancy, tenant)
                .await
                .map_err(|error| error.context(format!("the `{}` step failed", job.name())))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_pipelines() {
        assert_eq!(
            Pipeline::create().names().collect::<Vec<_>>(),
            ["create_database", "migrate_database", "seed_database"]
        );
        assert_eq!(
            Pipeline::delete().names().collect::<Vec<_>>(),
            ["delete_database", "delete_domains"]
        );
    }
}
