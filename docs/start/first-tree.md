---
title: The first tree
summary: Make a tree of shop categories in Laravel Rust, from the migration to reading it.
order: 2
---

# The first tree

Categories of a shop, in three steps.

## 1. The columns

```rust
tx.schema()
    .create("categories", |table| {
        table.id();
        table.string("name");
        table.nested_set();
        table.timestamps();
    })
    .await?;
```

`nested_set()` comes from `laravel_nestedset::NestedSetBlueprint`. It adds `lft`, `rgt`, `parent_id` and their indexes.

## 2. The model

```rust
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
```

You never set `lft` and `rgt` yourself: the package keeps them.

## 3. The tree

```rust
let mut shop = Category::create_root(Category::create().name("Shop")).await?;
let mut phones = shop.create_child(Category::create().name("Phones")).await?;
let android = phones.create_child(Category::create().name("Android")).await?;
let iphone = phones.create_child(Category::create().name("iPhone")).await?;
let mut laptops = shop.create_child(Category::create().name("Laptops")).await?;
let tablets = laptops.create_after(Category::create().name("Tablets")).await?;
Category::create_root(Category::create().name("Blog")).await?;
```

```text
Shop
├── Phones
│   ├── Android
│   └── iPhone
├── Laptops
└── Tablets
Blog
```

The other pages use this tree.

## Read it

```rust
let below = shop.descendants().get().await?;
let breadcrumbs = android.ancestors().get().await?;
```

`below` holds Phones, Android, iPhone, Laptops and Tablets, in this order. `breadcrumbs` holds Shop and Phones.

## A table that exists already

A table with a `parent_id` becomes a tree too. Add the two other columns and
[let the package number it](../reference/checking.md#an-existing-table).
