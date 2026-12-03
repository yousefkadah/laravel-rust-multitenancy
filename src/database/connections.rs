//! The tenant connections registered with Laravel's database manager.

use std::collections::HashMap;
use std::sync::Mutex;

use laravel::config::database::{ConnectionConfig, Source};
use laravel::db;

use super::TenantDatabase;

/// Keeps a bounded set of tenant connections registered with Laravel's `DatabaseManager`.
///
/// Registering a connection doesn't open it. When more than `limit` tenants have connections,
/// the least recently used idle one is unregistered, which closes its pool once its last query
/// finishes. Connections a request is using are never evicted.
#[derive(Debug, Default)]
pub struct TenantConnections {
    state: Mutex<ConnectionsState>,
}

#[derive(Debug, Default)]
struct ConnectionsState {
    tick: u64,
    entries: HashMap<String, ConnectionEntry>,
}

#[derive(Debug)]
struct ConnectionEntry {
    fingerprint: String,
    last_used: u64,
    active: usize,
}

/// Marks a tenant connection as in use until dropped.
#[derive(Debug)]
pub struct ConnectionLease<'a> {
    connections: &'a TenantConnections,
    name: String,
}

impl Drop for ConnectionLease<'_> {
    fn drop(&mut self) {
        let mut state = self
            .connections
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(entry) = state.entries.get_mut(&self.name) {
            entry.active = entry.active.saturating_sub(1);
        }
    }
}

impl TenantConnections {
    /// Register the tenant's connection if needed, and lease it until the lease drops.
    pub fn lease(&self, database: &TenantDatabase, limit: usize) -> ConnectionLease<'_> {
        let fingerprint = fingerprint(&database.config);
        let manager = db::manager();
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.tick += 1;
        let tick = state.tick;

        let registered = manager.connection_names().contains(&database.connection);
        match state.entries.get_mut(&database.connection) {
            Some(entry) if registered && entry.fingerprint == fingerprint => {
                entry.last_used = tick;
                entry.active += 1;
            }
            _ => {
                manager.add_connection(database.connection.clone(), database.config.clone());
                state.entries.insert(
                    database.connection.clone(),
                    ConnectionEntry {
                        fingerprint,
                        last_used: tick,
                        active: 1,
                    },
                );
            }
        }

        while state.entries.len() > limit.max(1) {
            let idle = state
                .entries
                .iter()
                .filter(|(name, entry)| entry.active == 0 && **name != database.connection)
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(name, _)| name.clone());
            let Some(name) = idle else { break };
            state.entries.remove(&name);
            manager.remove_connection(&name);
        }

        ConnectionLease {
            connections: self,
            name: database.connection.clone(),
        }
    }

    /// Forget and unregister a tenant's connection, such as after its database was dropped.
    pub fn forget(&self, connection: &str) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.entries.remove(connection);
        db::manager().remove_connection(connection);
    }

    /// How many tenant connections are registered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entries
            .len()
    }

    /// Whether no tenant connection is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// What tells two tenant connection configurations apart, without keeping secrets around.
fn fingerprint(config: &ConnectionConfig) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    if let Source::Url(url) = &config.source {
        url.hash(&mut hasher);
    }
    for sql in &config.init_sql {
        sql.as_str().hash(&mut hasher);
    }
    config.max_connections.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}
