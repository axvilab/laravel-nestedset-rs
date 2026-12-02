mod support;

use laravel::db;
use laravel::testing::prelude::*;
use laravel_nestedset::{Arrangement, IntoTree, LoadRelatives, NestedSet, NewNode, TreeChange, TreeChanged};
use serde_json::json;

use crate::support::{
    Category, Folder, MenuItem, Product, Tag, assert_valid, create_tables, on_each_database, statements,
};

/// Builds this shop and returns it by name:
///
/// ```text
/// Shop
///   Phones
///     Android
///     iPhone
///   Laptops
///   Tablets
/// Blog
/// ```
async fn catalog() -> laravel::Result<Catalog> {
    let mut shop = Category::create_root(Category::create().name("Shop")).await?;
    let mut phones = shop.create_child(Category::create().name("Phones")).await?;
    let android = phones.create_child(Category::create().name("Android")).await?;
    let iphone = phones.create_child(Category::create().name("iPhone")).await?;
    let laptops = shop.create_child(Category::create().name("Laptops")).await?;
    let tablets = shop.create_child(Category::create().name("Tablets")).await?;
    let blog = Category::create_root(Category::create().name("Blog")).await?;
    Ok(Catalog {
        shop: fresh(&shop).await?,
        phones: fresh(&phones).await?,
        android: fresh(&android).await?,
        iphone: fresh(&iphone).await?,
        laptops: fresh(&laptops).await?,
        tablets: fresh(&tablets).await?,
        blog: fresh(&blog).await?,
    })
}

struct Catalog {
    shop: Category,
    phones: Category,
    android: Category,
    iphone: Category,
    laptops: Category,
    tablets: Category,
    blog: Category,
}

async fn fresh(node: &Category) -> laravel::Result<Category> {
    Ok(Category::find(node.id).await?.expect("the node exists"))
}

/// The table as an indented outline, in tree order, checking the invariants on the way.
async fn outline() -> laravel::Result<Vec<String>> {
    let nodes = Category::query().scope(Category::default_order).get().await?;
    assert_valid(&nodes);
    let report = Category::check_tree().await?;
    assert!(!report.is_broken(), "{report:?}");
    Ok(nodes.into_flat_tree().into_iter().map(|node| node.name).collect())
}

fn names(nodes: Vec<Category>) -> Vec<String> {
    nodes.into_iter().map(|node| node.name).collect()
}

async fn moves_a_subtree_into_another_parent(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog {
            mut phones, laptops, ..
        } = catalog().await?;

        phones.append_to(&laptops).await?;
        assert_eq!(
            outline().await?,
            ["Shop", "Laptops", "Phones", "Android", "iPhone", "Tablets", "Blog"]
        );
        assert_eq!(phones.parent_id, Some(laptops.id), "the moved node is reloaded");
        let laptops = fresh(&laptops).await?;
        assert_eq!(
            names(laptops.descendants().get().await?),
            ["Phones", "Android", "iPhone"]
        );
        Ok(())
    })
    .await
}

async fn moves_to_every_place(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog {
            mut tablets,
            phones,
            mut android,
            mut laptops,
            blog,
            ..
        } = catalog().await?;

        tablets.prepend_to(&phones).await?;
        assert_eq!(
            outline().await?,
            ["Shop", "Phones", "Tablets", "Android", "iPhone", "Laptops", "Blog"]
        );

        android.insert_after(&fresh(&blog).await?).await?;
        assert_eq!(android.parent_id, None, "a neighbor of a root is a root");
        assert_eq!(
            outline().await?,
            ["Shop", "Phones", "Tablets", "iPhone", "Laptops", "Blog", "Android"]
        );

        laptops.insert_before(&fresh(&phones).await?).await?;
        assert_eq!(
            outline().await?,
            ["Shop", "Laptops", "Phones", "Tablets", "iPhone", "Blog", "Android"]
        );

        let mut phones = fresh(&phones).await?;
        phones.make_root().await?;
        assert_eq!(phones.parent_id, None);
        assert_eq!(
            outline().await?,
            ["Shop", "Laptops", "Blog", "Android", "Phones", "Tablets", "iPhone"]
        );
        Ok(())
    })
    .await
}

async fn moves_up_and_down_among_siblings(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog {
            mut tablets, phones, ..
        } = catalog().await?;

        assert!(tablets.up(2).await?);
        assert_eq!(
            outline().await?,
            ["Shop", "Tablets", "Phones", "Android", "iPhone", "Laptops", "Blog"]
        );
        assert!(!tablets.up(1).await?, "nothing before the first child");

        let mut phones = fresh(&phones).await?;
        assert!(phones.down(1).await?);
        assert_eq!(
            outline().await?,
            ["Shop", "Tablets", "Laptops", "Phones", "Android", "iPhone", "Blog"]
        );
        assert!(!phones.down(1).await?, "nothing after the last child");
        assert!(!phones.up(0).await?);
        Ok(())
    })
    .await
}

async fn refuses_impossible_moves(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog {
            mut phones, android, ..
        } = catalog().await?;

        let error = phones
            .append_to(&android)
            .await
            .expect_err("a node can't go below itself");
        assert!(error.to_string().contains("below it"), "{error}");
        let itself = phones.clone();
        let error = phones
            .insert_after(&itself)
            .await
            .expect_err("a node can't go next to itself");
        assert!(error.to_string().contains("itself"), "{error}");

        let mut header = MenuItem::create_root(MenuItem::create().menu_id(1).title("Header")).await?;
        let footer = MenuItem::create_root(MenuItem::create().menu_id(2).title("Footer")).await?;
        let error = header.append_to(&footer).await.expect_err("trees stay apart");
        assert!(error.to_string().contains("another tree"), "{error}");

        assert_eq!(
            outline().await?,
            ["Shop", "Phones", "Android", "iPhone", "Laptops", "Tablets", "Blog"]
        );
        Ok(())
    })
    .await
}

async fn deletes_a_subtree_and_closes_the_gap(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog { phones, .. } = catalog().await?;

        assert_eq!(phones.delete_subtree().await?, 3);
        assert_eq!(outline().await?, ["Shop", "Laptops", "Tablets", "Blog"]);
        Ok(())
    })
    .await
}

async fn reads_siblings_parent_and_depth(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog {
            shop,
            phones,
            android,
            iphone,
            laptops,
            tablets,
            blog,
        } = catalog().await?;

        assert_eq!(names(laptops.siblings().get().await?), ["Phones", "Tablets"]);
        assert_eq!(names(phones.next_siblings().get().await?), ["Laptops", "Tablets"]);
        assert_eq!(names(tablets.prev_siblings().get().await?), ["Phones", "Laptops"]);
        assert_eq!(
            laptops.next_sibling().await?.map(|node| node.name),
            Some("Tablets".into())
        );
        assert_eq!(
            laptops.prev_sibling().await?.map(|node| node.name),
            Some("Phones".into())
        );
        assert_eq!(phones.prev_sibling().await?.map(|node| node.name), None);
        assert_eq!(names(shop.siblings().get().await?), ["Blog"], "roots are siblings");

        assert_eq!(android.parent().await?.map(|node| node.name), Some("Phones".into()));
        assert!(shop.parent().await?.is_none());
        assert_eq!(
            (shop.depth().await?, phones.depth().await?, android.depth().await?),
            (0, 1, 2)
        );

        assert!(android.is_child_of(&phones) && !android.is_child_of(&shop));
        assert!(android.is_sibling_of(&iphone) && !android.is_sibling_of(&android));
        assert!(!blog.is_sibling_of(&android));

        let leaves = Category::leaves().scope(Category::default_order).get().await?;
        assert_eq!(names(leaves), ["Android", "iPhone", "Laptops", "Tablets", "Blog"]);
        let reversed = Category::query().scope(Category::reversed).first().await?;
        assert_eq!(reversed.map(|node| node.name), Some("Blog".into()));
        Ok(())
    })
    .await
}

async fn builds_nested_and_flat_trees(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog { phones, .. } = catalog().await?;

        let tree = Category::query()
            .scope(Category::default_order)
            .get()
            .await?
            .into_tree();
        let outline: Vec<(String, usize, Vec<String>)> = tree
            .iter()
            .map(|top| {
                let children = top.children.iter().map(|child| child.node.name.clone()).collect();
                (top.node.name.clone(), top.depth, children)
            })
            .collect();
        assert_eq!(
            outline,
            [
                (
                    "Shop".into(),
                    0,
                    vec!["Phones".into(), "Laptops".into(), "Tablets".into()]
                ),
                ("Blog".into(), 0, vec![]),
            ]
        );
        assert_eq!(tree[0].children[0].children[1].depth, 2);

        let subtree = phones.descendants().get().await?.into_tree();
        let json = serde_json::to_value(&subtree)?;
        assert_eq!(json[0]["name"], json!("Android"), "a subtree's top is its first level");
        assert_eq!(json[0]["depth"], json!(0));
        assert_eq!(json[1]["children"], json!([]));
        assert!(json[0]["lft"].is_number(), "the model's fields are flattened in");

        let flat = Category::query()
            .scope(Category::reversed)
            .get()
            .await?
            .into_flat_tree();
        assert_eq!(
            names(flat),
            ["Blog", "Shop", "Tablets", "Laptops", "Phones", "iPhone", "Android"],
            "siblings keep the query's order"
        );
        Ok(())
    })
    .await
}

async fn creates_a_tree_and_new_neighbors(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;

        let mut shop = Category::create_tree(NewNode::new(Category::create().name("Shop")).children([
            NewNode::new(Category::create().name("Phones")).children([
                NewNode::new(Category::create().name("Android")),
                NewNode::new(Category::create().name("iPhone")),
            ]),
            NewNode::new(Category::create().name("Laptops")),
        ]))
        .await?;
        assert_eq!((shop.lft, shop.rgt), (1, 10), "the root is reloaded");

        let mut laptops = Category::first_where(Category::name.eq("Laptops")).await?.unwrap();
        laptops.create_before(Category::create().name("Tablets")).await?;
        laptops.create_after(Category::create().name("Cameras")).await?;
        shop.create_child_tree(
            NewNode::new(Category::create().name("Audio"))
                .children([NewNode::new(Category::create().name("Headphones"))]),
        )
        .await?;
        assert_eq!(shop.descendant_count(), 8, "the parent is reloaded");

        assert_eq!(
            outline().await?,
            [
                "Shop",
                "Phones",
                "Android",
                "iPhone",
                "Tablets",
                "Laptops",
                "Cameras",
                "Audio",
                "Headphones"
            ]
        );
        Ok(())
    })
    .await
}

async fn checks_and_fixes_a_broken_tree(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog {
            phones,
            android,
            laptops,
            ..
        } = catalog().await?;

        // Break it the way plain writes do: a row deleted with a query, a bound overwritten, and
        // a parent changed without moving the bounds.
        Category::query().filter(Category::id.eq(phones.id)).delete().await?;
        let (laptops_id, android_id) = (laptops.id, android.id);
        db::query!("UPDATE categories SET rgt = 3 WHERE id = {laptops_id}")
            .update()
            .await?;
        db::query!("UPDATE categories SET parent_id = {laptops_id} WHERE id = {android_id}")
            .update()
            .await?;

        let report = Category::check_tree().await?;
        assert!(report.is_broken());
        assert!(report.oddness.contains(&laptops.id), "{report:?}");
        assert!(report.missing_parent.len() == 1, "iPhone lost its parent: {report:?}");
        assert!(!report.wrong_parent.is_empty(), "{report:?}");

        let changed = Category::fix_tree().await?;
        assert!(changed > 0);
        assert!(!Category::check_tree().await?.is_broken());
        assert_eq!(
            outline().await?,
            ["Shop", "Laptops", "Android", "Tablets", "iPhone", "Blog"],
            "an orphan becomes a root where it stood"
        );
        assert_eq!(Category::fix_tree().await?, 0, "a valid tree needs no changes");
        Ok(())
    })
    .await
}

async fn fills_bounds_from_parent_ids(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        // A table migrated from a plain parent_id tree: every bound is 0.
        db::query!(
            "INSERT INTO categories (id, name, lft, rgt, parent_id) VALUES
             (1, 'Shop', 0, 0, NULL), (2, 'Phones', 0, 0, 1), (3, 'Android', 0, 0, 2),
             (4, 'Laptops', 0, 0, 1), (5, 'Blog', 0, 0, NULL)"
        )
        .insert()
        .await?;
        assert!(Category::check_tree().await?.is_broken());

        assert_eq!(Category::fix_tree().await?, 5);
        assert_eq!(outline().await?, ["Shop", "Phones", "Android", "Laptops", "Blog"]);
        Ok(())
    })
    .await
}

async fn filters_any_query_with_tree_conditions(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog {
            shop, phones, android, ..
        } = catalog().await?;

        let query = |condition| Category::query().filter(condition).scope(Category::default_order).get();
        assert_eq!(
            names(query(Category::where_descendant_of(&shop) & Category::name.ne("Laptops")).await?),
            ["Phones", "Android", "iPhone", "Tablets"]
        );
        assert_eq!(
            names(query(Category::where_descendant_or_self(&phones)).await?),
            ["Phones", "Android", "iPhone"]
        );
        assert_eq!(
            names(query(Category::where_ancestor_of(&android)).await?),
            ["Shop", "Phones"]
        );
        assert_eq!(
            names(query(Category::where_ancestor_or_self(&android)).await?),
            ["Shop", "Phones", "Android"]
        );
        assert_eq!(
            names(query(Category::where_child_of(&shop)).await?),
            ["Phones", "Laptops", "Tablets"]
        );
        assert_eq!(names(query(Category::where_root()).await?), ["Shop", "Blog"]);
        assert_eq!(
            names(query(Category::where_has_parent() & Category::where_has_children()).await?),
            ["Phones"]
        );
        assert_eq!(
            names(query(Category::where_leaf() & !Category::where_descendant_of(&phones)).await?),
            ["Laptops", "Tablets", "Blog"]
        );
        Ok(())
    })
    .await
}

async fn loads_relatives_by_key(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog {
            shop, phones, android, ..
        } = catalog().await?;

        assert_eq!(names(Category::ancestors_of(android.id).await?), ["Shop", "Phones"]);
        assert_eq!(
            names(Category::ancestors_and_self_of(android.id).await?),
            ["Shop", "Phones", "Android"]
        );
        assert_eq!(names(Category::descendants_of(phones.id).await?), ["Android", "iPhone"]);
        assert_eq!(
            names(Category::descendants_and_self_of(phones.id).await?),
            ["Phones", "Android", "iPhone"]
        );
        assert_eq!(
            names(Category::children_of(shop.id).await?),
            ["Phones", "Laptops", "Tablets"]
        );

        let subtree = Category::subtree_of(phones.id).await?;
        assert_eq!(subtree.node.name, "Phones");
        assert_eq!(subtree.children.len(), 2);

        let error = Category::ancestors_of(-1).await.expect_err("no such node");
        assert!(error.to_string().contains("no longer exists"), "{error}");
        Ok(())
    })
    .await
}

async fn loads_relatives_of_a_list_at_once(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        catalog().await?;

        let leaves = Category::leaves().scope(Category::default_order).get().await?;
        let (results, sql) = statements(async || leaves.with_ancestors().await).await?;
        assert_eq!(sql.len(), 1, "one query for the whole list: {sql:#?}");
        let paths: Vec<(String, Vec<String>)> = results
            .into_iter()
            .map(|result| (result.node.name, names(result.ancestors)))
            .collect();
        assert_eq!(
            paths,
            [
                ("Android".into(), vec!["Shop".into(), "Phones".into()]),
                ("iPhone".into(), vec!["Shop".into(), "Phones".into()]),
                ("Laptops".into(), vec!["Shop".into()]),
                ("Tablets".into(), vec!["Shop".into()]),
                ("Blog".into(), vec![]),
            ]
        );

        let roots = Category::roots().get().await?;
        let trees = roots.with_descendants().await?;
        let outline: Vec<(String, Vec<String>)> = trees
            .iter()
            .map(|tree| {
                (
                    tree.node.name.clone(),
                    tree.children.iter().map(|child| child.node.name.clone()).collect(),
                )
            })
            .collect();
        assert_eq!(
            outline,
            [
                ("Shop".into(), vec!["Phones".into(), "Laptops".into(), "Tablets".into()]),
                ("Blog".into(), vec![]),
            ]
        );
        assert_eq!(trees[0].children[0].children.len(), 2, "grandchildren are nested too");

        let json = serde_json::to_value(Vec::<Category>::new().with_ancestors().await?)?;
        assert_eq!(json, json!([]), "an empty list needs no query");
        Ok(())
    })
    .await
}

async fn keeps_the_depth_column_current(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let mut docs = Folder::create_root(Folder::create().name("Docs")).await?;
        let mut guides = docs.create_child(Folder::create().name("Guides")).await?;
        let mut install = guides.create_child(Folder::create().name("Install")).await?;
        install.create_after(Folder::create().name("Upgrade")).await?;
        let mut blog = Folder::create_root(Folder::create().name("Blog")).await?;
        assert_eq!((docs.depth, guides.depth, install.depth, blog.depth), (0, 1, 2, 0));
        assert_eq!(install.depth().await?, 2, "read from the column");

        guides.append_to(&blog).await?;
        blog.make_root().await?;
        let depths = |rows: Vec<Folder>| rows.into_iter().map(|row| (row.name, row.depth)).collect::<Vec<_>>();
        let all = Folder::query().scope(Folder::default_order).get().await?;
        assert_eq!(
            depths(all),
            [
                ("Docs".into(), 0),
                ("Blog".into(), 0),
                ("Guides".into(), 1),
                ("Install".into(), 2),
                ("Upgrade".into(), 2),
            ]
        );
        let level_one = Folder::query().filter(Folder::depth.eq(1)).get().await?;
        assert_eq!(depths(level_one), [("Guides".into(), 1)]);

        db::query!("UPDATE folders SET depth = 9").update().await?;
        let report = Folder::check_tree().await?;
        assert_eq!(report.wrong_depth.len(), 5, "{report:?}");
        assert_eq!(Folder::fix_tree().await?, 5);
        assert!(!Folder::check_tree().await?.is_broken());
        assert_eq!(Folder::find(install.id).await?.unwrap().depth, 2);
        Ok(())
    })
    .await
}

async fn arranges_a_tree_from_a_nested_list(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog {
            mut shop,
            phones,
            android,
            iphone,
            laptops,
            tablets,
            blog,
        } = catalog().await?;

        let changed = Category::arrange(vec![
            Arrangement::new(blog.id).children([Arrangement::new(tablets.id)]),
            Arrangement::new(shop.id).children([
                Arrangement::new(laptops.id),
                Arrangement::new(phones.id).children([Arrangement::new(iphone.id), Arrangement::new(android.id)]),
            ]),
        ])
        .await?;
        assert!(changed > 0);
        assert_eq!(
            outline().await?,
            ["Blog", "Tablets", "Shop", "Laptops", "Phones", "iPhone", "Android"]
        );

        // A drag-and-drop editor sends JSON with `id` keys; nodes it leaves out keep their parent
        // and come after the listed ones.
        let body = format!(r#"[{{"id": {}}}, {{"id": {}, "children": []}}]"#, tablets.id, phones.id);
        let items: Vec<Arrangement<i64>> = serde_json::from_str(&body)?;
        shop = fresh(&shop).await?;
        shop.arrange_children(items).await?;
        assert_eq!(
            outline().await?,
            ["Blog", "Shop", "Tablets", "Phones", "iPhone", "Android", "Laptops"]
        );
        assert_eq!(shop.descendant_count(), 5, "the anchor is reloaded");
        Ok(())
    })
    .await
}

async fn refuses_impossible_arrangements(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog {
            mut shop,
            mut phones,
            blog,
            ..
        } = catalog().await?;
        let before = outline().await?;

        let error = Category::arrange(vec![Arrangement::new(blog.id), Arrangement::new(blog.id)])
            .await
            .expect_err("listed twice");
        assert!(error.to_string().contains("more than once"), "{error}");

        let error = Category::arrange(vec![Arrangement::new(blog.id), Arrangement::new(-1)])
            .await
            .expect_err("no such node");
        assert!(error.to_string().contains("no longer exists"), "{error}");

        let error = shop
            .arrange_children(vec![Arrangement::new(shop.id)])
            .await
            .expect_err("a node can't go below itself");
        assert!(error.to_string().contains("below it"), "{error}");
        let error = phones
            .arrange_children(vec![Arrangement::new(shop.id)])
            .await
            .expect_err("an ancestor can't go below its descendant");
        assert!(error.to_string().contains("below it"), "{error}");

        let header = MenuItem::create_root(MenuItem::create().menu_id(1).title("Header")).await?;
        let footer = MenuItem::create_root(MenuItem::create().menu_id(2).title("Footer")).await?;
        let error = MenuItem::arrange(vec![Arrangement::new(header.id), Arrangement::new(footer.id)])
            .await
            .expect_err("one tree at a time");
        assert!(error.to_string().contains("no longer exists"), "{error}");

        assert_eq!(outline().await?, before, "nothing changed");
        assert_eq!(Category::arrange(Vec::new()).await?, 0);
        Ok(())
    })
    .await
}

async fn counts_and_finds_related_rows_in_subtrees(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog {
            shop,
            phones,
            android,
            iphone,
            laptops,
            blog,
            ..
        } = catalog().await?;
        for (category, name, published) in [
            (android.id, "Pixel", true),
            (android.id, "Galaxy", false),
            (iphone.id, "iPhone 17", true),
            (phones.id, "Case", true),
            (laptops.id, "ThinkPad", true),
        ] {
            Product::create()
                .category_id(category)
                .name(name)
                .published(published)
                .await?;
        }

        let in_phones = Product::query()
            .filter(Category::where_in_subtree(&phones, Product::category_id) & Product::published.eq(true))
            .get()
            .await?;
        let mut names: Vec<String> = in_phones.into_iter().map(|product| product.name).collect();
        names.sort();
        assert_eq!(names, ["Case", "Pixel", "iPhone 17"]);

        let nodes = vec![
            shop.clone(),
            phones.clone(),
            android.clone(),
            laptops.clone(),
            blog.clone(),
        ];
        let (counts, sql) = statements(async || nodes.with_subtree_counts(Product::category_id).await).await?;
        assert_eq!(sql.len(), 1, "one query for the list: {sql:#?}");
        let counts: Vec<(String, u64)> = counts.into_iter().map(|entry| (entry.node.name, entry.count)).collect();
        assert_eq!(
            counts,
            [
                ("Shop".into(), 5),
                ("Phones".into(), 4),
                ("Android".into(), 2),
                ("Laptops".into(), 1),
                ("Blog".into(), 0),
            ]
        );

        let published = vec![shop, android]
            .with_subtree_counts_where(Product::category_id, Product::published.eq(true))
            .await?;
        let json = serde_json::to_value(&published)?;
        assert_eq!(
            (json[0]["name"].clone(), json[0]["count"].clone()),
            (json!("Shop"), json!(4))
        );
        assert_eq!(json[1]["count"], json!(1));

        // A scoped table counts inside each tree only. Its keys overlap the categories', so the
        // products start over.
        Product::query().delete().await?;
        let mut header = MenuItem::create_root(MenuItem::create().menu_id(1).title("Header")).await?;
        let mut footer = MenuItem::create_root(MenuItem::create().menu_id(2).title("Footer")).await?;
        let blog_link = header.create_child(MenuItem::create().menu_id(1).title("Blog")).await?;
        footer
            .create_child(MenuItem::create().menu_id(2).title("About"))
            .await?;
        Product::create()
            .category_id(blog_link.id)
            .name("Post")
            .published(true)
            .await?;
        let menus = MenuItem::roots()
            .get()
            .await?
            .with_subtree_counts_where(Product::category_id, Product::published.eq(true))
            .await?;
        let counts: Vec<(String, u64)> = menus.into_iter().map(|entry| (entry.node.title, entry.count)).collect();
        assert_eq!(counts, [("Header".into(), 1), ("Footer".into(), 0)]);
        Ok(())
    })
    .await
}

async fn finds_nodes_by_path_and_lists_allowed_parents(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog {
            shop, phones, android, ..
        } = catalog().await?;

        assert_eq!(android.path(Category::name, "/").await?, "Shop/Phones/Android");
        assert_eq!(android.path(Category::name, " › ").await?, "Shop › Phones › Android");

        let found = Category::find_by_path(Category::name, "/Shop/Phones/Android/").await?;
        assert_eq!(found.map(|node| node.id), Some(android.id));
        assert!(Category::find_by_path(Category::name, "Shop/Android").await?.is_none());
        assert!(
            Category::find_by_path(Category::name, "Phones").await?.is_none(),
            "paths start at a root"
        );
        assert!(Category::find_by_path(Category::name, "").await?.is_none());
        let below = shop.find_by_path_below(Category::name, "Phones/iPhone").await?;
        assert_eq!(below.map(|node| node.name), Some("iPhone".into()));

        let allowed = phones.allowed_parents().get().await?;
        assert_eq!(names(allowed), ["Shop", "Laptops", "Tablets", "Blog"]);

        let options: Vec<(String, usize)> = Category::query()
            .scope(Category::default_order)
            .get()
            .await?
            .into_flat_tree_with_depth()
            .into_iter()
            .map(|(node, depth)| (node.name, depth))
            .collect();
        assert_eq!(
            options,
            [
                ("Shop".into(), 0),
                ("Phones".into(), 1),
                ("Android".into(), 2),
                ("iPhone".into(), 2),
                ("Laptops".into(), 1),
                ("Tablets".into(), 1),
                ("Blog".into(), 0),
            ]
        );
        Ok(())
    })
    .await
}

async fn dispatches_tree_changed_after_each_write(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let events = laravel::event::fake();
        let key = |node: &Category| Some(node.id.to_string());

        let mut shop = Category::create_root(Category::create().name("Shop")).await?;
        let mut phones = shop.create_child(Category::create().name("Phones")).await?;
        let blog = Category::create_root(Category::create().name("Blog")).await?;
        phones.append_to(&blog).await?;
        Category::arrange(vec![Arrangement::new(blog.id), Arrangement::new(shop.id)]).await?;
        assert_eq!(Category::fix_tree().await?, 0, "a valid tree: no Fixed event");
        let phones_key = key(&phones);
        phones.delete_subtree().await?;

        let changes: Vec<(TreeChange, Option<String>)> = events
            .dispatched::<TreeChanged>()
            .into_iter()
            .map(|event| {
                assert!(event.is_for::<Category>() && !event.is_for::<MenuItem>());
                (event.change, event.key.clone())
            })
            .collect();
        assert_eq!(
            changes,
            [
                (TreeChange::Created, key(&shop)),
                (TreeChange::Created, phones_key.clone()),
                (TreeChange::Created, key(&blog)),
                (TreeChange::Moved, phones_key.clone()),
                (TreeChange::Arranged, None),
                (TreeChange::Deleted, phones_key),
            ]
        );
        Ok(())
    })
    .await
}

async fn works_with_uuid_keys(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let mut rust = Tag::create_root(Tag::create().name("Rust")).await?;
        let mut web = rust.create_child(Tag::create().name("Web")).await?;
        let axum = web.create_child(Tag::create().name("Axum")).await?;
        let mut db = rust.create_child(Tag::create().name("Databases")).await?;
        let php = Tag::create_root(Tag::create().name("PHP")).await?;

        db.insert_before(&web).await?;
        let tags = |rows: Vec<Tag>| rows.into_iter().map(|tag| tag.name).collect::<Vec<_>>();
        assert_eq!(tags(Tag::ancestors_of(axum.id).await?), ["Rust", "Web"]);

        Tag::arrange(vec![
            Arrangement::new(php.id).children([Arrangement::new(web.id)]),
            Arrangement::new(rust.id),
        ])
        .await?;
        let all = Tag::query().scope(Tag::default_order).get().await?;
        assert_valid(&all);
        assert_eq!(tags(all), ["PHP", "Web", "Axum", "Rust", "Databases"]);

        let id = db.id;
        db::query!("UPDATE tags SET lft = 0, rgt = 0 WHERE id = {id}")
            .update()
            .await?;
        assert!(Tag::check_tree().await?.is_broken());
        assert!(Tag::fix_tree().await? > 0);
        assert!(!Tag::check_tree().await?.is_broken());
        Ok(())
    })
    .await
}

async fn copies_subtrees(app: Application) -> laravel::Result<()> {
    app.scope(async || {
        create_tables().await?;
        let Catalog {
            phones,
            android,
            laptops,
            blog,
            ..
        } = catalog().await?;

        let copy = phones.copy_to(&laptops).await?;
        assert_ne!(copy.id, phones.id);
        assert_eq!((copy.name.as_str(), copy.parent_id), ("Phones", Some(laptops.id)));
        assert_eq!(
            outline().await?,
            [
                "Shop", "Phones", "Android", "iPhone", "Laptops", "Phones", "Android", "iPhone", "Tablets", "Blog"
            ]
        );
        let copied_children = copy.children().get().await?;
        assert!(copied_children.iter().all(|child| child.parent_id == Some(copy.id)));
        assert_eq!(
            names(phones.children().get().await?),
            ["Android", "iPhone"],
            "the original stays"
        );

        // Into its own subtree: the copy is of the subtree as it was.
        let android = fresh(&android).await?;
        fresh(&phones).await?.copy_to(&android).await?;
        let below_android = fresh(&android).await?.descendants().get().await?;
        assert_eq!(names(below_android), ["Phones", "Android", "iPhone"]);

        let root = fresh(&blog).await?.copy_as_root().await?;
        assert_eq!((root.name.as_str(), root.parent_id), ("Blog", None));
        assert_eq!(outline().await?.last().map(String::as_str), Some("Blog"));

        // Into another tree of a scoped table: the copies take the target's scope.
        let mut header = MenuItem::create_root(MenuItem::create().menu_id(1).title("Header")).await?;
        let mut blog_link = header.create_child(MenuItem::create().menu_id(1).title("Blog")).await?;
        blog_link
            .create_child(MenuItem::create().menu_id(1).title("Archive"))
            .await?;
        let footer = MenuItem::create_root(MenuItem::create().menu_id(2).title("Footer")).await?;
        let copy = fresh_menu(&blog_link).await?.copy_to(&footer).await?;
        assert_eq!(copy.menu_id, 2);
        let footer_tree = MenuItem::query().filter(MenuItem::menu_id.eq(2)).get().await?;
        assert_valid(&footer_tree);
        assert_eq!(footer_tree.len(), 3);
        assert!(!MenuItem::check_tree().await?.is_broken());
        Ok(())
    })
    .await
}

async fn fresh_menu(item: &MenuItem) -> laravel::Result<MenuItem> {
    Ok(MenuItem::find(item.id).await?.expect("the item exists"))
}

on_each_database! {
    moves_a_subtree_into_another_parent => "nestedset_move_parent",
    moves_to_every_place => "nestedset_move_places",
    moves_up_and_down_among_siblings => "nestedset_up_down",
    refuses_impossible_moves => "nestedset_bad_moves",
    deletes_a_subtree_and_closes_the_gap => "nestedset_delete",
    reads_siblings_parent_and_depth => "nestedset_siblings",
    builds_nested_and_flat_trees => "nestedset_to_tree",
    creates_a_tree_and_new_neighbors => "nestedset_create_tree",
    checks_and_fixes_a_broken_tree => "nestedset_fix",
    fills_bounds_from_parent_ids => "nestedset_fill",
    filters_any_query_with_tree_conditions => "nestedset_conditions",
    loads_relatives_by_key => "nestedset_by_key",
    loads_relatives_of_a_list_at_once => "nestedset_batch",
    keeps_the_depth_column_current => "nestedset_depth",
    arranges_a_tree_from_a_nested_list => "nestedset_arrange",
    refuses_impossible_arrangements => "nestedset_bad_arrange",
    counts_and_finds_related_rows_in_subtrees => "nestedset_counts",
    finds_nodes_by_path_and_lists_allowed_parents => "nestedset_paths",
    dispatches_tree_changed_after_each_write => "nestedset_events",
    works_with_uuid_keys => "nestedset_uuid",
    copies_subtrees => "nestedset_copy",
}
