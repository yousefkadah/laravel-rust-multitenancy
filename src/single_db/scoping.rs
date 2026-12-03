//! Scoping queries and writes to the active tenant.

use laravel::db::Builder;
use laravel::model::Draft;

use super::BelongsToTenant;
use crate::error::TenancyError;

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
