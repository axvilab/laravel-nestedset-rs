mod support;

use laravel::testing::prelude::*;
use laravel_nestedset::NestedSet;

use crate::support::{Category, MenuItem, assert_valid, categories, create_tables, on_each_database};

async fn builds_a_tree_with_valid_bounds(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;

        let mut shop = Category::create_root(Category::create().name("Shop")).await?;
        let mut phones = shop.create_child(Category::create().name("Phones")).await?;
        phones.create_child(Category::create().name("Android")).await?;
        phones.create_child(Category::create().name("iPhone")).await?;
        shop.create_child(Category::create().name("Laptops")).await?;
        shop.create_first_child(Category::create().name("Deals")).await?;
        Category::create_root(Category::create().name("Blog")).await?;

        let (s, p) = (Some(shop.id), Some(phones.id));
        assert_eq!(
            categories().await?,
            [
                ("Shop".into(), 1, 12, None),
                ("Deals".into(), 2, 3, s),
                ("Phones".into(), 4, 9, s),
                ("Android".into(), 5, 6, p),
                ("iPhone".into(), 7, 8, p),
                ("Laptops".into(), 10, 11, s),
                ("Blog".into(), 13, 14, None),
            ]
        );
        assert_eq!((shop.lft, shop.rgt), (1, 12), "the parent is reloaded");

        let all = Category::query().get().await?;
        assert_valid(&all);
        Ok(())
    })
    .await
}

async fn queries_descendants_ancestors_and_children(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;

        let mut shop = Category::create_root(Category::create().name("Shop")).await?;
        let mut phones = shop.create_child(Category::create().name("Phones")).await?;
        let android = phones.create_child(Category::create().name("Android")).await?;
        shop.create_child(Category::create().name("Laptops")).await?;
        let shop = Category::find(shop.id).await?.unwrap();
        let phones = Category::find(phones.id).await?.unwrap();

        let names = |nodes: Vec<Category>| nodes.into_iter().map(|node| node.name).collect::<Vec<_>>();
        assert_eq!(names(shop.descendants().get().await?), ["Phones", "Android", "Laptops"]);
        assert_eq!(names(phones.descendants_and_self().get().await?), ["Phones", "Android"]);
        assert_eq!(names(shop.children().get().await?), ["Phones", "Laptops"]);
        assert_eq!(names(android.ancestors().get().await?), ["Shop", "Phones"]);
        assert_eq!(
            names(android.ancestors_and_self().get().await?),
            ["Shop", "Phones", "Android"]
        );
        assert_eq!(names(Category::roots().get().await?), ["Shop"]);

        assert!(shop.is_root() && !android.is_root());
        assert!(android.is_leaf() && !phones.is_leaf());
        assert!(android.is_descendant_of(&shop) && shop.is_ancestor_of(&android));
        assert!(!shop.is_descendant_of(&android));
        assert_eq!(shop.descendant_count(), 3);
        Ok(())
    })
    .await
}

async fn keeps_scoped_trees_apart(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;

        let mut header = MenuItem::create_root(MenuItem::create().menu_id(1).title("Header")).await?;
        let mut footer = MenuItem::create_root(MenuItem::create().menu_id(2).title("Footer")).await?;
        header.create_child(MenuItem::create().menu_id(1).title("Blog")).await?;
        let about = footer
            .create_child(MenuItem::create().menu_id(2).title("About"))
            .await?;
        header
            .create_child(MenuItem::create().menu_id(1).title("Books"))
            .await?;

        assert_eq!((header.lft, header.rgt), (1, 6));
        assert_eq!((footer.lft, footer.rgt), (1, 4), "each scope numbers its own tree");
        assert_eq!(about.menu_id, 2);

        let header_tree = MenuItem::query().filter(MenuItem::menu_id.eq(1)).get().await?;
        let footer_tree = MenuItem::query().filter(MenuItem::menu_id.eq(2)).get().await?;
        assert_valid(&header_tree);
        assert_valid(&footer_tree);

        let titles: Vec<String> = header
            .descendants()
            .get()
            .await?
            .into_iter()
            .map(|item| item.title)
            .collect();
        assert_eq!(titles, ["Blog", "Books"]);
        Ok(())
    })
    .await
}

async fn a_child_of_a_deleted_node_fails(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;

        let mut shop = Category::create_root(Category::create().name("Shop")).await?;
        Category::query().filter(Category::id.eq(shop.id)).delete().await?;

        let error = shop
            .create_child(Category::create().name("Phones"))
            .await
            .expect_err("the parent is gone");
        assert!(error.to_string().contains("no longer exists"), "{error}");
        assert_eq!(Category::query().count().await?, 0, "nothing was written");
        Ok(())
    })
    .await
}

/// Many writers append to one parent, each holding its own stale copy of it, while others add
/// roots. The tree lock makes them take turns, so the bounds stay valid.
async fn concurrent_writes_keep_the_tree_valid(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;

        let shop = Category::create_root(Category::create().name("Shop")).await?;
        let children = (0..16).map(|index| {
            let mut parent = shop.clone();
            async move {
                parent
                    .create_child(Category::create().name(format!("Child {index}")))
                    .await
            }
        });
        let roots = (0..4).map(|index| Category::create_root(Category::create().name(format!("Root {index}"))));
        let (children, roots) = tokio::join!(
            futures::future::try_join_all(children),
            futures::future::try_join_all(roots)
        );
        assert_eq!((children?.len(), roots?.len()), (16, 4));

        let all = Category::query().get().await?;
        assert_eq!(all.len(), 21);
        assert_valid(&all);
        let shop = Category::find(shop.id).await?.unwrap();
        assert_eq!(shop.descendant_count(), 16);
        Ok(())
    })
    .await
}

on_each_database! {
    builds_a_tree_with_valid_bounds => "nestedset_builds",
    queries_descendants_ancestors_and_children => "nestedset_queries",
    keeps_scoped_trees_apart => "nestedset_scopes",
    a_child_of_a_deleted_node_fails => "nestedset_deleted",
    concurrent_writes_keep_the_tree_valid => "nestedset_concurrent",
}

/// The in-memory SQLite runs above use one connection. A file database with a pool lets writers
/// really overlap: each takes the write lock before it reads a bound.
#[tokio::test]
async fn concurrent_writes_on_a_sqlite_pool() -> laravel::Result<()> {
    let path = std::env::temp_dir().join(format!("nestedset-concurrent-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut connection =
        laravel::config::database::ConnectionConfig::new(format!("sqlite://{}?mode=rwc", path.display()));
    connection.max_connections = 8;
    let result = concurrent_writes_keep_the_tree_valid(crate::support::app(connection)).await;
    let _ = std::fs::remove_file(&path);
    result
}
