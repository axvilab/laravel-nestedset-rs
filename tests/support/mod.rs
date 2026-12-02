#![allow(dead_code, unused_macros, unused_imports)]

use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::model::{Column, model};
use laravel::testing::prelude::*;
use laravel_nestedset::{NestedSet, NestedSetBlueprint, Scope};

#[model]
pub struct Category {
    pub id: i64,
    pub name: String,
    #[default]
    pub lft: i64,
    #[default]
    pub rgt: i64,
    pub parent_id: Option<i64>,
}

impl NestedSet for Category {
    fn lft_column() -> Column<Self, i64> {
        Category::lft
    }

    fn rgt_column() -> Column<Self, i64> {
        Category::rgt
    }

    fn parent_column() -> Column<Self, Option<i64>> {
        Category::parent_id
    }
}

#[model]
pub struct MenuItem {
    pub id: i64,
    pub menu_id: i64,
    pub title: String,
    #[default]
    pub lft: i64,
    #[default]
    pub rgt: i64,
    pub parent_id: Option<i64>,
}

impl NestedSet for MenuItem {
    fn lft_column() -> Column<Self, i64> {
        MenuItem::lft
    }

    fn rgt_column() -> Column<Self, i64> {
        MenuItem::rgt
    }

    fn parent_column() -> Column<Self, Option<i64>> {
        MenuItem::parent_id
    }

    fn scope(&self) -> Scope<Self> {
        Scope::new().by(MenuItem::menu_id, &self.menu_id)
    }
}

/// A tree with UUID keys.
#[model]
pub struct Tag {
    pub id: laravel::str::Uuid,
    pub name: String,
    #[default]
    pub lft: i64,
    #[default]
    pub rgt: i64,
    pub parent_id: Option<laravel::str::Uuid>,
}

impl NestedSet for Tag {
    fn lft_column() -> Column<Self, i64> {
        Tag::lft
    }

    fn rgt_column() -> Column<Self, i64> {
        Tag::rgt
    }

    fn parent_column() -> Column<Self, Option<laravel::str::Uuid>> {
        Tag::parent_id
    }
}

/// Rows of another table that point at tree nodes.
#[model]
pub struct Product {
    pub id: i64,
    pub category_id: i64,
    pub name: String,
    pub published: bool,
}

/// A tree that stores each node's depth.
#[model]
pub struct Folder {
    pub id: i64,
    pub name: String,
    #[default]
    pub lft: i64,
    #[default]
    pub rgt: i64,
    pub parent_id: Option<i64>,
    #[default]
    pub depth: i64,
}

impl NestedSet for Folder {
    fn lft_column() -> Column<Self, i64> {
        Folder::lft
    }

    fn rgt_column() -> Column<Self, i64> {
        Folder::rgt
    }

    fn parent_column() -> Column<Self, Option<i64>> {
        Folder::parent_id
    }

    fn depth_column() -> Option<Column<Self, i64>> {
        Some(Folder::depth)
    }
}

pub fn app(connection: ConnectionConfig) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .create()
}

pub async fn create_tables() -> laravel::Result<()> {
    let connection = db::default_connection()?;
    connection.schema().drop_if_exists("categories").await?;
    connection.schema().drop_if_exists("menu_items").await?;
    connection.schema().drop_if_exists("folders").await?;
    connection.schema().drop_if_exists("products").await?;
    connection.schema().drop_if_exists("tags").await?;
    connection
        .schema()
        .create("tags", |table| {
            table.uuid("id").primary();
            table.string("name");
            table.nested_set_uuid();
        })
        .await?;
    connection
        .schema()
        .create("products", |table| {
            table.id();
            table.big_integer("category_id");
            table.string("name");
            table.boolean("published");
        })
        .await?;
    connection
        .schema()
        .create("folders", |table| {
            table.id();
            table.string("name");
            table.nested_set();
            table.nested_set_depth();
        })
        .await?;
    connection
        .schema()
        .create("categories", |table| {
            table.id();
            table.string("name");
            table.nested_set();
        })
        .await?;
    connection
        .schema()
        .create("menu_items", |table| {
            table.id();
            table.big_integer("menu_id");
            table.string("title");
            table.nested_set_scoped(&["menu_id"]);
        })
        .await?;
    Ok(())
}

/// Every row of a tree, as `(name, lft, rgt, parent)` in tree order.
pub async fn categories() -> laravel::Result<Vec<(String, i64, i64, Option<i64>)>> {
    let rows = Category::query().order_by(Category::lft.asc()).get().await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.name, row.lft, row.rgt, row.parent_id))
        .collect())
}

/// Checks the nested set invariants over `nodes` of one tree: bounds are `1..=2n` without gaps
/// or repeats, `lft < rgt`, and each node sits inside its parent.
pub fn assert_valid<M: NestedSet>(nodes: &[M]) {
    let mut bounds: Vec<i64> = nodes.iter().flat_map(|node| [node.lft(), node.rgt()]).collect();
    bounds.sort_unstable();
    let expected: Vec<i64> = (1..=i64::try_from(nodes.len() * 2).unwrap()).collect();
    assert_eq!(bounds, expected, "bounds have gaps or repeats");
    for node in nodes {
        assert!(node.lft() < node.rgt(), "lft < rgt");
        if let Some(parent) = node.parent_key() {
            let parent = nodes
                .iter()
                .find(|candidate| candidate.node_key() == parent)
                .expect("the parent exists");
            assert!(node.is_descendant_of(parent), "a node sits inside its parent");
        }
    }
}

/// One test per scenario and database: SQLite in memory, and a fresh database named `$database`
/// on the PostgreSQL and MySQL servers that `NESTEDSET_TEST_POSTGRES_URL` and
/// `NESTEDSET_TEST_MYSQL_URL` name.
macro_rules! on_each_database {
    ($($scenario:ident => $database:literal,)*) => {
        mod sqlite {
            $(
                #[tokio::test]
                async fn $scenario() -> laravel::Result<()> {
                    let mut connection = ConnectionConfig::new("sqlite::memory:");
                    connection.max_connections = 1;
                    super::$scenario(crate::support::app(connection)).await
                }
            )*
            use laravel::config::database::ConnectionConfig;
        }

        #[cfg(feature = "postgres")]
        mod postgres {
            $(
                #[tokio::test]
                async fn $scenario() -> laravel::Result<()> {
                    let url = std::env::var("NESTEDSET_TEST_POSTGRES_URL")?;
                    let mut connection = crate::support::fresh_database(&url, $database).await?;
                    connection.max_connections = 8;
                    super::$scenario(crate::support::app(connection)).await
                }
            )*
        }

        #[cfg(feature = "mysql")]
        mod mysql {
            $(
                #[tokio::test]
                async fn $scenario() -> laravel::Result<()> {
                    let url = std::env::var("NESTEDSET_TEST_MYSQL_URL")?;
                    let mut connection = crate::support::fresh_database(&url, $database).await?;
                    connection.max_connections = 8;
                    super::$scenario(crate::support::app(connection)).await
                }
            )*
        }
    };
}

/// A connection to a new, empty database named `name` on the server that `url` points at, so each
/// test has a database of its own.
#[cfg(any(feature = "postgres", feature = "mysql"))]
pub async fn fresh_database(url: &str, name: &str) -> laravel::Result<ConnectionConfig> {
    use laravel::config::database::Database;
    use laravel::db::DatabaseManager;
    use laravel::db::sqlx::AssertSqlSafe;

    let (server, _) = url.rsplit_once('/').expect("the URL names a database");
    let force = if url.starts_with("postgres") {
        " WITH (FORCE)"
    } else {
        ""
    };
    let connection = DatabaseManager::new(&Database::default(), "/tmp").connect(ConnectionConfig::new(url))?;
    for sql in [
        format!("DROP DATABASE IF EXISTS {name}{force}"),
        format!("CREATE DATABASE {name}"),
    ] {
        connection.query(AssertSqlSafe(sql)).statement().await?;
    }
    connection.close().await;
    Ok(ConnectionConfig::new(format!("{server}/{name}")))
}

pub(crate) use on_each_database;

/// Runs `run` and returns its result with the SQL of every query it ran.
pub async fn statements<T>(run: impl AsyncFnOnce() -> laravel::Result<T>) -> laravel::Result<(T, Vec<String>)> {
    use std::sync::{Arc, Mutex};

    let statements = Arc::new(Mutex::new(Vec::new()));
    let listening = Arc::new(Mutex::new(true));
    db::listen({
        let statements = Arc::clone(&statements);
        let listening = Arc::clone(&listening);
        move |query| {
            if *listening.lock().unwrap() {
                statements.lock().unwrap().push(query.sql.clone());
            }
        }
    });
    let result = run().await?;
    *listening.lock().unwrap() = false;
    let statements = statements.lock().unwrap().clone();
    Ok((result, statements))
}
