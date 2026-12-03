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

mod belongs_to_tenant;
mod scoping;

pub use belongs_to_tenant::BelongsToTenant;
pub use scoping::{fill, guard, owns, scope};
