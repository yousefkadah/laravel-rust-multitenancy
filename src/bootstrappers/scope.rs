use std::any::Any;
use std::sync::Arc;

use crate::tenancy::Tenancy;
use crate::tenant::Tenant;

/// What the bootstrappers set up for one run of tenant code.
///
/// Bootstrappers don't change global state: they record here what the tenant's code should run
/// with, and the [`Tenancy`] service applies it to exactly that code, so concurrent requests for
/// different tenants never see each other's settings.
pub struct TenantScope {
    tenancy: Tenancy,
    tenant: Arc<Tenant>,
    connection: Option<String>,
    propagate: bool,
    span: Option<tracing::Span>,
    guards: Vec<Box<dyn Any + Send + Sync>>,
}

impl std::fmt::Debug for TenantScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TenantScope")
            .field("tenant", &self.tenant.id)
            .field("connection", &self.connection)
            .field("propagate", &self.propagate)
            .finish_non_exhaustive()
    }
}

/// What a finished scope applies to the tenant's code.
pub(crate) struct Applied {
    pub connection: Option<String>,
    pub propagate: bool,
    pub span: Option<tracing::Span>,
    pub guards: Vec<Box<dyn Any + Send + Sync>>,
}

impl TenantScope {
    pub(crate) fn new(tenancy: Tenancy, tenant: Arc<Tenant>) -> Self {
        Self {
            tenancy,
            tenant,
            connection: None,
            propagate: false,
            span: None,
            guards: Vec::new(),
        }
    }

    /// The tenant being initialized.
    #[must_use]
    pub fn tenant(&self) -> &Tenant {
        &self.tenant
    }

    /// The tenancy service.
    #[must_use]
    pub const fn tenancy(&self) -> &Tenancy {
        &self.tenancy
    }

    /// Make `connection` the default database connection of the tenant's code.
    pub fn use_connection(&mut self, connection: impl Into<String>) {
        self.connection = Some(connection.into());
    }

    /// The default connection the tenant's code will use, if a bootstrapper set one.
    #[must_use]
    pub fn connection(&self) -> Option<&str> {
        self.connection.as_deref()
    }

    /// Carry the tenant into queued work dispatched by the tenant's code.
    pub fn propagate_to_queue(&mut self) {
        self.propagate = true;
    }

    /// Run the tenant's code inside `span`.
    pub fn instrument(&mut self, span: tracing::Span) {
        self.span = Some(span);
    }

    /// Keep `guard` alive until the tenant's code finishes, then drop it.
    pub fn keep(&mut self, guard: impl Any + Send + Sync) {
        self.guards.push(Box::new(guard));
    }

    pub(crate) fn finish(self) -> Applied {
        Applied {
            connection: self.connection,
            propagate: self.propagate,
            span: self.span,
            guards: self.guards,
        }
    }
}
