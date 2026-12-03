//! Events about domains.

use laravel::event::Event;
use serde::{Deserialize, Serialize};

use crate::tenant::Domain;

/// A domain was added to a tenant.
#[derive(Debug, Clone, Serialize, Deserialize, Event)]
pub struct DomainCreated {
    /// The new domain.
    pub domain: Domain,
}

/// A domain was removed from a tenant.
#[derive(Debug, Clone, Serialize, Deserialize, Event)]
pub struct DomainDeleted {
    /// The removed domain.
    pub domain: Domain,
}
