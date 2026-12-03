//! Tenants, their domains, where they're stored, and which one the running code belongs to.
//!
//! | File | What |
//! | --- | --- |
//! | `model.rs` | [`Tenant`], its reserved [`keys`] and [`TenantStatus`] |
//! | `domain.rs` | [`Domain`] and domain normalization |
//! | `id_generator.rs` | [`IdGenerator`], UUIDv7 by default |
//! | `repository.rs` | [`TenantRepository`] and the central-database default |
//! | `cached_repository.rs` | [`CachedTenantRepository`], a decorator for any repository |
//! | `context.rs` | [`current`](context::current): the tenant the running code belongs to |

mod cached_repository;
pub mod context;
mod domain;
mod id_generator;
mod model;
mod repository;

pub use cached_repository::CachedTenantRepository;
pub use domain::{Domain, normalize_domain, validate_domain};
pub use id_generator::{IdGenerator, UuidV7Generator};
pub(crate) use model::now;
pub use model::{Tenant, TenantStatus, keys, validate_id};
pub use repository::{DatabaseTenantRepository, TenantRepository};
