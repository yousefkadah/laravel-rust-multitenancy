//! `tenants:run`: the child process it starts runs entirely as its tenant. This file is its own test
//! binary, because the process-wide tenant can be set only once.

mod common;

use laravel::testing::prelude::*;

#[laravel::test]
async fn a_process_started_for_a_tenant_runs_as_it() {
    let dir = common::directory();
    let operator = common::configure_in(&dir).create();
    common::migrate(&operator).await;
    common::create_tenant(&operator, "acme", "acme.localhost").await;

    let child = common::configure_in(&dir)
        .with_envs([("TENANCY_RUN_TENANT", "acme")])
        .create();
    child
        .scope(async || {
            assert_eq!(tenancy::current_id().as_deref(), Some("acme"));
            assert_eq!(
                laravel::db::manager().default_connection_name(),
                "tenant:acme"
            );
            let body = "from a command";
            laravel::db::query!("INSERT INTO notes (body) VALUES ({body})")
                .insert()
                .await
                .unwrap();
        })
        .await;
    child.command("tenants:list").await.assert_successful();

    operator
        .get("http://acme.localhost/notes")
        .await
        .assert_see("from a command");
}
