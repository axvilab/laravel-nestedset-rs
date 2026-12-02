mod support;

use laravel::testing::prelude::*;
use laravel_nestedset::{NestedSet, Scope};

use crate::support::{Category, Folder, MenuItem, assert_valid, categories, create_tables, on_each_database};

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

        let all = Category::query().order_by(Category::lft.asc()).get().await?;
        assert_eq!(all.len(), 21);
        assert_valid(&all);
        let shop = Category::find(shop.id).await?.unwrap();
        assert_eq!(shop.descendant_count(), 16);
        Ok(())
    })
    .await
}

async fn create_root_in_numbers_each_tree_on_its_own(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let in_menu = |menu: i64| Scope::new().by(MenuItem::menu_id, &menu);

        let header = MenuItem::create_root_in(in_menu(1), MenuItem::create().menu_id(1).title("Header")).await?;
        let footer = MenuItem::create_root_in(in_menu(2), MenuItem::create().menu_id(2).title("Footer")).await?;
        let extra = MenuItem::create_root_in(in_menu(1), MenuItem::create().menu_id(1).title("Extra")).await?;
        assert_eq!((header.lft, header.rgt), (1, 2));
        assert_eq!((footer.lft, footer.rgt), (1, 2), "each tree starts at 1");
        assert_eq!((extra.lft, extra.rgt), (3, 4), "roots of one tree follow each other");
        assert_eq!(extra.parent_id, None);

        // The scope fills the create: a different value in the builder loses.
        let filled = MenuItem::create_root_in(in_menu(5), MenuItem::create().menu_id(9).title("Filled")).await?;
        assert_eq!((filled.menu_id, filled.lft), (5, 1));

        let folder = Folder::create_root_in(Scope::new(), Folder::create().name("Docs")).await?;
        assert_eq!((folder.lft, folder.rgt, folder.depth), (1, 2, 0));
        Ok(())
    })
    .await
}

async fn create_root_in_refuses_a_scope_of_other_columns(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let error = MenuItem::create_root_in(Scope::new(), MenuItem::create().menu_id(3).title("Lost"))
            .await
            .expect_err("the scope names none of the model's scope columns");
        assert!(error.to_string().contains("isn't in the scope"), "{error}");
        assert_eq!(MenuItem::query().count().await?, 0, "nothing was written");
        Ok(())
    })
    .await
}

/// Writers in one new tree, and in many new trees beside a tree that grows, all at once.
async fn concurrent_create_root_in_keeps_every_tree_valid(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let in_menu = |menu: i64| Scope::new().by(MenuItem::menu_id, &menu);

        let same_tree = (0..16).map(|index| {
            MenuItem::create_root_in(in_menu(1), MenuItem::create().menu_id(1).title(format!("Root {index}")))
        });
        futures::future::try_join_all(same_tree).await?;

        let header = MenuItem::create_root_in(in_menu(2), MenuItem::create().menu_id(2).title("Header")).await?;
        let new_trees = (10..26)
            .map(|menu| MenuItem::create_root_in(in_menu(menu), MenuItem::create().menu_id(menu).title("Thread")));
        let children = (0..8).map(|index| {
            let mut header = header.clone();
            async move {
                header
                    .create_child(MenuItem::create().menu_id(2).title(format!("Child {index}")))
                    .await
            }
        });
        let (roots, children) = tokio::join!(
            futures::future::try_join_all(new_trees),
            futures::future::try_join_all(children)
        );
        assert_eq!((roots?.len(), children?.len()), (16, 8));

        assert!(!MenuItem::check_tree().await?.is_broken());
        for menu in [1, 2].into_iter().chain(10..26) {
            let tree = MenuItem::query().filter(MenuItem::menu_id.eq(menu)).get().await?;
            assert_valid(&tree);
        }
        let first = MenuItem::query().filter(MenuItem::menu_id.eq(1)).count().await?;
        assert_eq!(first, 16);
        Ok(())
    })
    .await
}

/// Inserts, moves, and deletes on different parts of one tree, all at once.
async fn concurrent_moves_and_deletes_keep_the_tree_valid(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let mut shop = Category::create_root(Category::create().name("Shop")).await?;
        let mut parents = Vec::new();
        for index in 0..6 {
            let mut parent = shop
                .create_child(Category::create().name(format!("Parent {index}")))
                .await?;
            for leaf in 0..3 {
                parent
                    .create_child(Category::create().name(format!("Leaf {index}.{leaf}")))
                    .await?;
            }
            parents.push(parent);
        }
        let leaves = |index: usize| async move {
            let parent = Category::first_where(Category::name.eq(format!("Parent {index}")))
                .await?
                .unwrap();
            parent.children().get().await
        };

        let mut work = Vec::new();
        for index in 0..2 {
            for leaf in leaves(index).await? {
                let target = parents[5 - index].clone();
                work.push(Box::pin(async move {
                    let mut leaf = leaf;
                    leaf.append_to(&target).await
                })
                    as std::pin::Pin<
                        Box<dyn std::future::Future<Output = laravel::Result<()>> + Send>,
                    >);
            }
        }
        for leaf in leaves(2).await? {
            work.push(Box::pin(async move { leaf.delete_subtree().await.map(drop) }));
        }
        for parent in &parents[3..5] {
            let mut parent = parent.clone();
            work.push(Box::pin(async move {
                parent.create_child(Category::create().name("New")).await.map(drop)
            }));
        }
        futures::future::try_join_all(work).await?;

        let all = Category::query().get().await?;
        assert_valid(&all);
        assert!(!Category::check_tree().await?.is_broken());
        assert_eq!(all.len(), 1 + 6 + 18 - 3 + 2);
        Ok(())
    })
    .await
}

/// Many writers in one tree beside new trees whose scope values sort right next to it, over and
/// over: on MySQL, locks on one tree must not reach into its neighbours.
async fn writers_in_neighbouring_trees_never_deadlock(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let in_menu = |menu: i64| Scope::new().by(MenuItem::menu_id, &menu);
        for round in 0..20_i64 {
            let base = 1_000 + round * 100;
            let tree =
                MenuItem::create_root_in(in_menu(base), MenuItem::create().menu_id(base).title("Thread")).await?;
            let replies = (0..12).map(|index| {
                let mut tree = tree.clone();
                async move {
                    tree.create_child(MenuItem::create().menu_id(base).title(format!("Reply {index}")))
                        .await
                }
            });
            let threads = (1..7).map(|offset| {
                let menu = base + offset;
                MenuItem::create_root_in(in_menu(menu), MenuItem::create().menu_id(menu).title("New thread"))
            });
            let (replies, threads) = tokio::join!(
                futures::future::try_join_all(replies),
                futures::future::try_join_all(threads)
            );
            assert_eq!((replies?.len(), threads?.len()), (12, 6), "round {round}");
        }
        assert!(!MenuItem::check_tree().await?.is_broken());
        Ok(())
    })
    .await
}

/// Writes inside the caller's own transaction share its locks: a second write to the same tree
/// doesn't wait for the commit the first one holds its lock until.
async fn writes_in_one_transaction_share_their_locks(app: Application) -> laravel::Result<()> {
    use std::time::{Duration, Instant};

    Box::pin(app.scope(async || {
        create_tables().await?;
        let started = Instant::now();
        Box::pin(laravel::db::transaction(async |_| {
            let mut root = Category::create_root(Category::create().name("Root")).await?;
            let a = root.create_child(Category::create().name("A")).await?;
            let b = root.create_child(Category::create().name("B")).await?;
            root.create_child(Category::create().name("C")).await?;
            a.delete_subtree().await?;
            b.delete_subtree().await?;
            // Another tree in the same transaction.
            let mut header = MenuItem::create_root(MenuItem::create().menu_id(1).title("Header")).await?;
            header.create_child(MenuItem::create().menu_id(1).title("Blog")).await?;
            Ok(())
        }))
        .await?;
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "took {:?}",
            started.elapsed()
        );
        assert_eq!(categories().await?.len(), 2);
        assert!(!Category::check_tree().await?.is_broken());
        assert!(!MenuItem::check_tree().await?.is_broken());

        // The locks are gone after the commit: a write from a new transaction doesn't wait.
        let started = Instant::now();
        let mut root = Category::query()
            .filter(Category::name.eq("Root"))
            .first()
            .await?
            .unwrap();
        root.create_child(Category::create().name("After commit")).await?;
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "took {:?}",
            started.elapsed()
        );

        // And after a rollback.
        let failed = Box::pin(laravel::db::transaction(async |_| {
            let mut root = Category::query()
                .filter(Category::name.eq("Root"))
                .first()
                .await?
                .unwrap();
            root.create_child(Category::create().name("Rolled back")).await?;
            Err::<(), _>(laravel::Error::msg("roll back"))
        }))
        .await;
        assert!(failed.is_err());
        let started = Instant::now();
        let mut root = Category::query()
            .filter(Category::name.eq("Root"))
            .first()
            .await?
            .unwrap();
        root.create_child(Category::create().name("After rollback")).await?;
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "took {:?}",
            started.elapsed()
        );

        let names: Vec<String> = categories().await?.into_iter().map(|row| row.0).collect();
        assert_eq!(names, ["Root", "C", "After commit", "After rollback"]);
        assert!(!Category::check_tree().await?.is_broken());
        Ok(())
    }))
    .await
}

on_each_database! {
    builds_a_tree_with_valid_bounds => "nestedset_builds",
    queries_descendants_ancestors_and_children => "nestedset_queries",
    keeps_scoped_trees_apart => "nestedset_scopes",
    a_child_of_a_deleted_node_fails => "nestedset_deleted",
    concurrent_writes_keep_the_tree_valid => "nestedset_concurrent",
    create_root_in_numbers_each_tree_on_its_own => "nestedset_root_in",
    create_root_in_refuses_a_scope_of_other_columns => "nestedset_root_in_scope",
    concurrent_create_root_in_keeps_every_tree_valid => "nestedset_root_in_concurrent",
    concurrent_moves_and_deletes_keep_the_tree_valid => "nestedset_mixed_concurrent",
    writers_in_neighbouring_trees_never_deadlock => "nestedset_neighbours",
    writes_in_one_transaction_share_their_locks => "nestedset_one_transaction",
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
