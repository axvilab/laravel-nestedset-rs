mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::testing::prelude::*;
use laravel_nestedset::{NestedSet, NestedSetServiceProvider};

use crate::support::{Category, create_tables};

fn app() -> Application {
    let mut connection = ConnectionConfig::new("sqlite::memory:");
    connection.max_connections = 1;
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .with_providers(|providers| {
            providers.add(NestedSetServiceProvider::new().model::<Category>());
        })
        .create()
}

#[tokio::test]
async fn checks_and_fixes_from_the_console() -> laravel::Result<()> {
    let app = app();
    let broken = app
        .scope(async || {
            create_tables().await?;
            let mut shop = Category::create_root(Category::create().name("Shop")).await?;
            let phones = shop.create_child(Category::create().name("Phones")).await?;
            let id = phones.id;
            db::query!("UPDATE categories SET lft = 7 WHERE id = {id}")
                .update()
                .await?;
            Ok::<_, laravel::Error>(id)
        })
        .await?;

    app.command("nestedset:check")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("`categories` is broken.")
        .assert_output_contains(&broken.to_string());

    app.command("nestedset:fix categories")
        .await
        .assert_successful()
        .assert_error_output_contains("`categories`: fixed 1 rows.");

    app.command("nestedset:check categories")
        .await
        .assert_successful()
        .assert_error_output_contains("`categories` is valid.");

    app.command("nestedset:fix")
        .await
        .assert_successful()
        .assert_error_output_contains("needed no changes");

    app.command("nestedset:check posts")
        .await
        .assert_exit_code(2)
        .assert_error_output_contains("No nested set model uses the table `posts`");

    let valid = app
        .scope(async || Ok::<_, laravel::Error>(!Category::check_tree().await?.is_broken()))
        .await?;
    assert!(valid);
    Ok(())
}
