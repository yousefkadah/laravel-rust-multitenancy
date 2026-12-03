//! Single-database tenancy: tenants share tables, told apart by a `tenant_id` column.

mod common;

use laravel::db::sqlx::AssertSqlSafe;
use laravel::model::{Changes, Column, Draft, Hooks, create, model, update};
use laravel::testing::prelude::*;
use tenancy::NewTenant;
use tenancy::single_db::{self, BelongsToTenant};

#[model(hooks)]
pub struct Post {
    pub id: i64,
    #[default]
    pub tenant_id: String,
    pub title: String,
}

impl BelongsToTenant for Post {
    fn tenant_column() -> Column<Self, String> {
        Post::tenant_id
    }
}

impl Hooks for Post {
    async fn creating(post: &mut Draft<Self>) -> laravel::Result<()> {
        single_db::fill(post)
    }

    async fn updating(&mut self, _changes: &Changes<Self>) -> laravel::Result<()> {
        single_db::guard(self)
    }

    async fn deleting(&self) -> laravel::Result<()> {
        single_db::guard(self)
    }
}

/// Tenants without databases of their own: everything stays on the central connection.
fn shared_database_app() -> Application {
    common::configure()
        .with_envs([
            ("TENANCY_BOOTSTRAPPERS", "cache,queue"),
            ("TENANCY_CREATE_DATABASE", "false"),
            ("TENANCY_MIGRATE_DATABASE", "false"),
        ])
        .create()
}

#[laravel::test(app = shared_database_app)]
async fn tenants_share_tables_but_only_see_their_rows(app: Application) -> laravel::Result<()> {
    common::migrate(&app).await;
    laravel::db::default_connection()?
        .query(AssertSqlSafe(
            "CREATE TABLE posts (id INTEGER PRIMARY KEY AUTOINCREMENT, \
             tenant_id TEXT NOT NULL DEFAULT '', title TEXT NOT NULL)"
                .to_owned(),
        ))
        .statement()
        .await?;
    let tenancy = tenancy::tenancy().await?;
    let acme = tenancy.create(NewTenant::with_id("acme")).await?;
    let beta = tenancy.create(NewTenant::with_id("beta")).await?;

    tenancy
        .run(&acme, async { create!(Post { title: "acme post" }).await })
        .await??;
    tenancy
        .run(&beta, async { create!(Post { title: "beta post" }).await })
        .await??;

    let mine = tenancy
        .run(&acme, async {
            Post::query().scope(single_db::scope).get().await
        })
        .await??;
    assert_eq!(mine.len(), 1);
    assert_eq!(
        (mine[0].title.as_str(), mine[0].tenant_id.as_str()),
        ("acme post", "acme"),
        "the tenant column is filled in"
    );
    let every = Post::query().scope(single_db::scope).get().await?;
    assert_eq!(every.len(), 2, "the central app sees every tenant's rows");

    let mut beta_post = Post::query()
        .filter(Post::tenant_id.eq("beta"))
        .get()
        .await?
        .remove(0);
    assert!(
        !tenancy
            .run(&acme, async { single_db::owns(&beta_post) })
            .await?
    );
    let hijack = tenancy
        .run(&acme, async {
            update!(beta_post { title: "hijacked" }).await
        })
        .await?;
    assert!(hijack.is_err(), "a tenant can't change another's rows");
    let forged = tenancy
        .run(&acme, async {
            create!(Post {
                title: "forged",
                tenant_id: "beta"
            })
            .await
        })
        .await?;
    assert!(forged.is_err(), "a tenant can't write rows for another");
    Ok(())
}
