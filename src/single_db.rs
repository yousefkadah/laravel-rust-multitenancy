//! Single-database tenancy: every tenant's rows in shared tables, told apart by a `tenant_id`
//! column.
//!
//! Laravel Rust has no global query scopes, so a tenant-owned model takes two small steps: it
//! implements [`BelongsToTenant`] to name its tenant column, and its hooks call [`fill`] and
//! [`guard`]. Queries then go through [`scope`]:
//!
//! ```ignore
//! use laravel::model::{Draft, Hooks, model};
//! use tenancy::single_db::{self, BelongsToTenant};
//!
//! #[model(hooks)]
//! pub struct Post {
//!     pub id: i64,
//!     pub tenant_id: String,
//!     pub title: String,
//! }
//!
//! impl BelongsToTenant for Post {
//!     fn tenant_column() -> laravel::model::Column<Self, String> {
//!         Post::tenant_id
//!     }
//! }
//!
//! impl Hooks for Post {
//!     async fn creating(post: &mut Draft<Self>) -> laravel::Result<()> {
//!         single_db::fill(post)
//!     }
//!
//!     async fn updating(&mut self, _: &laravel::model::Changes<Self>) -> laravel::Result<()> {
//!         single_db::guard(self)
//!     }
//!
//!     async fn deleting(&self) -> laravel::Result<()> {
//!         single_db::guard(self)
//!     }
//! }
//!
//! // Only the current tenant's posts:
//! let posts = Post::query().scope(single_db::scope).get().await?;
//! ```
//!
//! In the central application (no active tenant), `scope` doesn't filter and `fill` leaves the
//! column alone, so admin code sees every tenant's rows.

use laravel::db::Builder;
use laravel::model::{Column, Draft, Model};

use crate::error::TenancyError;

/// A model whose rows belong to a tenant.
pub trait BelongsToTenant: Model {
    /// The column holding the owning tenant's ID, such as `Post::tenant_id`.
    fn tenant_column() -> Column<Self, String>;
}

/// Filter a query to the active tenant's rows. Use it with `Model::query().scope(scope)`.
pub fn scope<M: BelongsToTenant>(query: Builder<M>) -> Builder<M> {
    match crate::tenant::context::current_id() {
        Some(id) => query.filter(M::tenant_column().eq(id)),
        None => query,
    }
}

/// Fill the tenant column of a model about to be created with the active tenant's ID. Call it
/// from the model's `creating` hook.
///
/// # Errors
///
/// Fails with a `403` when the draft names another tenant than the active one.
pub fn fill<M: BelongsToTenant>(draft: &mut Draft<M>) -> laravel::Result<()> {
    let Some(id) = crate::tenant::context::current_id() else {
        return Ok(());
    };
    match draft.get(M::tenant_column()) {
        Some(existing) if existing != &id => Err(laravel::abort_with(
            403,
            "the model belongs to another tenant",
        )),
        _ => {
            draft.set(M::tenant_column(), id);
            Ok(())
        }
    }
}

/// Refuse to change or delete another tenant's model. Call it from the `updating` and `deleting`
/// hooks.
///
/// # Errors
///
/// Fails with [`TenancyError::TenantNotFound`] (a `404`) when the model belongs to another tenant.
pub fn guard<M: BelongsToTenant>(model: &M) -> laravel::Result<()> {
    let Some(id) = crate::tenant::context::current_id() else {
        return Ok(());
    };
    let owner = M::tenant_column().get(model);
    if owner == &id {
        Ok(())
    } else {
        Err(TenancyError::TenantNotFound(owner.clone()).into())
    }
}

/// Whether a model belongs to the active tenant. Always `true` in the central application.
#[must_use]
pub fn owns<M: BelongsToTenant>(model: &M) -> bool {
    crate::tenant::context::current_id().is_none_or(|id| M::tenant_column().get(model) == &id)
}
