//! The Rust code of the README and of the pages in `docs/` is code of this file, so a page can't
//! show what doesn't compile. `// …` on a page stands for what it leaves out.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use laravel::config::database::ConnectionConfig;
use laravel::db::Transaction;
use laravel::event::{Event, listener};
use laravel::model::{Column, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel_nestedset::{
    Arrangement, IntoTree, LoadRelatives, NestedSet, NestedSetBlueprint, NestedSetServiceProvider, NewNode, Scope,
    TreeChanged,
};

#[model]
pub struct Category {
    pub id: i64,
    pub name: String,
    #[default]
    pub lft: i64,
    #[default]
    pub rgt: i64,
    pub parent_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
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
pub struct Product {
    pub id: i64,
    pub category_id: i64,
    pub price: i64,
    pub on_sale: bool,
    pub published: bool,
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

#[model]
pub struct Folder {
    pub id: i64,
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

#[model]
pub struct Section {
    pub id: i64,
    #[column("_lft")]
    pub lft: i64,
    #[column("_rgt")]
    pub rgt: i64,
    pub parent_id: Option<i64>,
}

impl NestedSet for Section {
    fn lft_column() -> Column<Self, i64> {
        Section::lft
    }

    fn rgt_column() -> Column<Self, i64> {
        Section::rgt
    }

    fn parent_column() -> Column<Self, Option<i64>> {
        Section::parent_id
    }
}

#[listener]
async fn forget_the_menu(event: Event<TreeChanged>) {
    if event.is_for::<Category>() {
        let _ = (event.change, &event.key);
    }
}

async fn create_tables(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("categories", |table| {
            table.id();
            table.string("name");
            table.nested_set();
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("menu_items", |table| {
            table.id();
            table.foreign_id("menu_id");
            table.string("title");
            table.nested_set_scoped(&["menu_id"]);
        })
        .await?;
    tx.schema()
        .create("products", |table| {
            table.id();
            table.big_integer("category_id");
            table.big_integer("price");
            table.boolean("on_sale");
            table.boolean("published");
        })
        .await?;
    tx.schema()
        .create("folders", |table| {
            table.id();
            table.nested_set();
            table.nested_set_depth();
        })
        .await?;
    tx.schema()
        .create("old_folders", |table| {
            table.id();
            table.big_integer("parent_id").nullable();
            table.big_integer("lft").default(0);
            table.big_integer("rgt").default(0);
        })
        .await
}

/// Runs what `scenario` shows, on tables in memory.
async fn on_tables(scenario: impl AsyncFnOnce() -> laravel::Result<()>) -> laravel::Result<()> {
    let mut connection = ConnectionConfig::new("sqlite::memory:");
    connection.max_connections = 1;
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .with_providers(|providers| {
            providers.add(NestedSetServiceProvider::new().model::<Category>().model::<MenuItem>());
        })
        .create();
    app.scope(async || {
        laravel::db::transaction(async |tx| create_tables(tx).await).await?;
        scenario().await
    })
    .await
}

/// The tree of the first steps.
struct FirstTree {
    shop: Category,
    phones: Category,
    android: Category,
    iphone: Category,
    laptops: Category,
    tablets: Category,
}

async fn the_first_tree() -> laravel::Result<FirstTree> {
    let mut shop = Category::create_root(Category::create().name("Shop")).await?;
    let mut phones = shop.create_child(Category::create().name("Phones")).await?;
    let android = phones.create_child(Category::create().name("Android")).await?;
    let iphone = phones.create_child(Category::create().name("iPhone")).await?;
    let mut laptops = shop.create_child(Category::create().name("Laptops")).await?;
    let tablets = laptops.create_after(Category::create().name("Tablets")).await?;
    Category::create_root(Category::create().name("Blog")).await?;

    let fresh = async |node: &Category| Category::find_or_fail(node.id).await;
    Ok(FirstTree {
        shop: fresh(&shop).await?,
        phones: fresh(&phones).await?,
        android: fresh(&android).await?,
        iphone: fresh(&iphone).await?,
        laptops: fresh(&laptops).await?,
        tablets: fresh(&tablets).await?,
    })
}

#[allow(unused_must_use, clippy::needless_borrow)]
fn without_a_query(shop: &Category, phones: &Category, android: &Category, iphone: &Category) {
    android.is_leaf();
    shop.is_root();
    android.is_descendant_of(&shop);
    shop.is_ancestor_of(&android);
    android.is_child_of(&phones);
    android.is_sibling_of(&iphone);
    shop.descendant_count();
}

fn names(nodes: &[Category]) -> Vec<&str> {
    nodes.iter().map(|node| node.name.as_str()).collect()
}

#[tokio::test]
async fn reading() -> laravel::Result<()> {
    on_tables(async || {
        let FirstTree {
            shop,
            phones,
            android,
            iphone,
            laptops,
            tablets,
        } = the_first_tree().await?;

        let below = shop.descendants().get().await?;
        let breadcrumbs = android.ancestors().get().await?;
        assert_eq!(names(&below), ["Phones", "Android", "iPhone", "Laptops", "Tablets"]);
        assert_eq!(names(&breadcrumbs), ["Shop", "Phones"]);

        let everything_below = shop.descendants().get().await?;
        assert_eq!(everything_below.len(), 5);
        let phones_in_stock = shop.descendants().filter(Category::name.ne("Tablets")).count().await?;
        assert_eq!(phones_in_stock, 4);

        // The table of `docs/guide/reading.md`.
        assert_eq!(
            names(&phones.descendants_and_self().get().await?),
            ["Phones", "Android", "iPhone"]
        );
        assert_eq!(
            names(&android.ancestors_and_self().get().await?),
            ["Shop", "Phones", "Android"]
        );
        assert_eq!(names(&shop.children().get().await?), ["Phones", "Laptops", "Tablets"]);
        assert_eq!(names(&laptops.siblings().get().await?), ["Phones", "Tablets"]);
        assert_eq!(names(&phones.next_siblings().get().await?), ["Laptops", "Tablets"]);
        assert_eq!(names(&tablets.prev_siblings().get().await?), ["Phones", "Laptops"]);
        assert_eq!(names(&Category::roots().get().await?), ["Shop", "Blog"]);
        assert_eq!(
            names(&Category::leaves().get().await?),
            ["Android", "iPhone", "Laptops", "Tablets", "Blog"]
        );

        let parent = android.parent().await?;
        let next = laptops.next_sibling().await?;
        let previous = laptops.prev_sibling().await?;
        let depth = android.depth().await?;
        assert_eq!(parent.map(|node| node.name).as_deref(), Some("Phones"));
        assert_eq!(next.map(|node| node.name).as_deref(), Some("Tablets"));
        assert_eq!(previous.map(|node| node.name).as_deref(), Some("Phones"));
        assert_eq!(depth, 2);

        let all = Category::query().scope(Category::default_order).get().await?;
        let backwards = Category::query().scope(Category::reversed).get().await?;
        assert_eq!((all.len(), backwards.len()), (7, 7));

        without_a_query(&shop, &phones, &android, &iphone);
        assert!(android.is_leaf() && shop.is_root() && android.is_sibling_of(&iphone));

        let id = phones.id;
        let breadcrumbs = Category::ancestors_of(id).await?;
        let below = Category::descendants_of(id).await?;
        let children = Category::children_of(id).await?;
        let branch = Category::subtree_of(id).await?;
        assert_eq!(
            (breadcrumbs.len(), below.len(), children.len(), branch.children.len()),
            (1, 2, 2, 2)
        );

        let pro_phones = Category::query()
            .filter(Category::where_descendant_of(&phones) & Category::name.contains("Pro"))
            .get()
            .await?;
        assert!(pro_phones.is_empty());
        Ok(())
    })
    .await
}

#[tokio::test]
async fn creating_and_moving() -> laravel::Result<()> {
    on_tables(async || {
        let FirstTree {
            mut phones,
            laptops,
            mut tablets,
            ..
        } = the_first_tree().await?;
        phones.append_to(&laptops).await?;
        let copy = phones.copy_to(&laptops).await?;
        let template = phones.copy_as_root().await?;
        assert_eq!((copy.name.as_str(), template.parent_id), ("Phones", None));

        tablets.up(1).await?;
        tablets.down(2).await?;
        phones.prepend_to(&laptops).await?;
        let tablets = Category::find_or_fail(tablets.id).await?;
        phones.insert_before(&tablets).await?;
        phones.insert_after(&tablets).await?;
        phones.make_root().await?;
        let deleted = phones.delete_subtree().await?;
        assert_eq!(deleted, 3);

        let mut shop = Category::create_tree(NewNode::new(Category::create().name("Shop")).children([
            NewNode::new(Category::create().name("Phones")).children([
                NewNode::new(Category::create().name("Android")),
                NewNode::new(Category::create().name("iPhone")),
            ]),
            NewNode::new(Category::create().name("Laptops")),
        ]))
        .await?;
        shop.create_child_tree(NewNode::new(Category::create().name("Audio")))
            .await?;
        assert_eq!(shop.descendant_count(), 5);

        let report = Category::check_tree().await?;
        assert!(!report.is_broken());
        if report.is_broken() {
            let changed = Category::fix_tree().await?;
            let _ = changed;
        }
        let _ = (
            report.oddness,
            report.duplicates,
            report.wrong_parent,
            report.missing_parent,
        );
        Ok(())
    })
    .await
}

#[tokio::test]
async fn lists_and_trees() -> laravel::Result<()> {
    on_tables(async || {
        let FirstTree {
            shop, phones, android, ..
        } = the_first_tree().await?;
        Product::create()
            .category_id(android.id)
            .price(300)
            .on_sale(true)
            .published(true)
            .await?;

        let phones_on_sale = Product::query()
            .filter(Category::where_in_subtree(&phones, Product::category_id) & Product::on_sale.eq(true))
            .order_by(Product::price.asc())
            .get()
            .await?;
        assert_eq!(phones_on_sale.len(), 1);

        let menu = Category::roots()
            .get()
            .await?
            .with_subtree_counts_where(Product::category_id, Product::published.eq(true))
            .await?;

        for entry in &menu {
            println!("{} ({})", entry.node.name, entry.count);
        }
        assert_eq!((menu[0].count, menu[1].count), (1, 0));
        let every = Category::roots()
            .get()
            .await?
            .with_subtree_counts(Product::category_id)
            .await?;
        assert_eq!(every[0].count, 1);

        let term = "Andr";
        let results = Category::query()
            .filter(Category::name.contains(term))
            .limit(20)
            .get()
            .await?
            .with_ancestors()
            .await?;

        for result in &results {
            let path: Vec<&str> = result.ancestors.iter().map(|node| node.name.as_str()).collect();
            println!("{} / {}", path.join(" / "), result.node.name);
        }
        assert_eq!(results[0].ancestors.len(), 2);
        assert_eq!(Category::roots().get().await?.with_descendants().await?.len(), 2);

        let tree = Category::query()
            .scope(Category::default_order)
            .get()
            .await?
            .into_tree();
        assert_eq!((tree.len(), tree[0].children.len()), (2, 3));

        let options: Vec<(String, i64)> = Category::query()
            .get()
            .await?
            .into_flat_tree_with_depth()
            .into_iter()
            .map(|(node, depth)| (format!("{}{}", "— ".repeat(depth), node.name), node.id))
            .collect();
        assert_eq!(options[2].0, "— — Android");

        let category = phones;
        let options: Vec<(String, i64)> = category
            .allowed_parents()
            .get()
            .await?
            .into_flat_tree_with_depth()
            .into_iter()
            .map(|(node, depth)| (format!("{}{}", "— ".repeat(depth), node.name), node.id))
            .collect();
        assert_eq!(options.len(), 4);

        let body = format!(r#"[{{ "id": {}, "children": [{{ "id": {} }}] }}]"#, shop.id, android.id);
        let items: Vec<Arrangement<i64>> = serde_json::from_str(&body)?;
        Category::arrange(items).await?;
        let mut shop = Category::find_or_fail(shop.id).await?;
        let items = vec![Arrangement::new(android.id)];
        shop.arrange_children(items).await?;
        assert_eq!(shop.children().get().await?[0].name, "Android");
        Ok(())
    })
    .await
}

/// A category with a slug, for `docs/guide/paths.md`.
mod with_slugs {
    use super::*;

    #[model]
    pub struct Category {
        pub id: i64,
        pub name: String,
        pub slug: String,
        pub lft: i64,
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

    async fn paths(android: Category, shop: Category) -> laravel::Result<()> {
        let address = android.path(Category::slug, "/").await?;
        let title = android.path(Category::name, " › ").await?;

        let found = Category::find_by_path(Category::slug, "shop/phones/android").await?;
        let below = shop.find_by_path_below(Category::slug, "phones/android").await?;
        drop((address, title, found, below));
        Ok(())
    }
}

#[tokio::test]
async fn several_trees_and_depths() -> laravel::Result<()> {
    on_tables(async || {
        let mut header = MenuItem::create_root(MenuItem::create().menu_id(1).title("Header")).await?;
        header.create_child(MenuItem::create().menu_id(1).title("Blog")).await?;

        let menu_id = 2;
        let root = MenuItem::create_root_in(
            Scope::new().by(MenuItem::menu_id, &menu_id),
            MenuItem::create().title("Footer"),
        )
        .await?;
        assert_eq!((root.menu_id, root.lft), (2, 1));

        let mut folder = Folder::create_root(Folder::create()).await?;
        folder.create_child(Folder::create()).await?;
        let top_two_levels = Folder::query()
            .filter(Folder::depth.le(1))
            .scope(Folder::default_order)
            .get()
            .await?;
        assert_eq!(top_two_levels.len(), 2);
        Ok(())
    })
    .await
}

#[test]
fn the_code_of_the_pages_is_here() {
    let here = squeeze(include_str!("docs.rs"));
    let readme = Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md");
    let missing: Vec<_> = pages()
        .iter()
        .chain([&readme])
        .flat_map(|page| blocks(page, "rust").into_iter().map(move |block| (page, block)))
        .filter(|(_, block)| {
            let mut statements = block.split("// …").flat_map(|piece| piece.split(";\n"));
            statements.any(|statement| !here.contains(&squeeze(statement)))
        })
        .map(|(page, block)| format!("{}:\n{block}", page.display()))
        .collect();

    assert!(
        missing.is_empty(),
        "code that isn't in tests/docs.rs:\n\n{}",
        missing.join("\n\n")
    );
}

#[test]
fn links_lead_to_pages() {
    for page in pages() {
        let text = read(&page);
        for link in text
            .split("](")
            .skip(1)
            .filter_map(|rest| rest.split_once(')'))
            .map(|(link, _)| link)
        {
            let file = link.split('#').next().unwrap_or_default();
            if file.is_empty() || link.starts_with("http") {
                continue;
            }
            let target = page.with_file_name(file);
            assert!(target.exists(), "{} links to {link}", page.display());
        }
    }
}

fn pages() -> Vec<PathBuf> {
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("docs")];
    let mut pages = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).expect("a folder of docs") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "md") {
                pages.push(path);
            }
        }
    }
    pages
}

fn read(page: &Path) -> String {
    fs::read_to_string(page).expect("a page")
}

fn blocks(page: &Path, language: &str) -> Vec<String> {
    read(page)
        .split(&format!("```{language}\n"))
        .skip(1)
        .filter_map(|rest| rest.split_once("```"))
        .map(|(block, _)| block.to_owned())
        .collect()
}

/// A page may break lines where this file doesn't, and rustfmt adds commas at their ends.
fn squeeze(code: &str) -> String {
    let code: String = code.split_whitespace().collect();
    code.replace(",)", ")")
}
