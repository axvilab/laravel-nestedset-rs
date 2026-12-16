---
title: Reading a tree
summary: Query ancestors, descendants, children and siblings, and use the tree as a condition in any query.
order: 3
---

# Reading a tree

Each of these is a query, so `filter`, `count` and `paginate` go on from it:

```rust
let below = shop.descendants().get().await?;
let phones_in_stock = shop.descendants().filter(Category::name.ne("Tablets")).count().await?;
```

| Query | For the tree of [the first steps](../start/first-tree.md) |
|---|---|
| `shop.descendants()` | Phones, Android, iPhone, Laptops, Tablets |
| `phones.descendants_and_self()` | Phones, Android, iPhone |
| `android.ancestors()` | Shop, Phones |
| `android.ancestors_and_self()` | Shop, Phones, Android |
| `shop.children()` | Phones, Laptops, Tablets |
| `laptops.siblings()` | Phones, Tablets |
| `phones.next_siblings()` | Laptops, Tablets |
| `tablets.prev_siblings()` | Phones, Laptops |
| `Category::roots()` | Shop, Blog |
| `Category::leaves()` | Android, iPhone, Laptops, Tablets, Blog |

One node at a time:

```rust
let parent = android.parent().await?;
let next = laptops.next_sibling().await?;
let previous = laptops.prev_sibling().await?;
let depth = android.depth().await?;
```

A query of your own comes in the tree's order with a scope:

```rust
let all = Category::query().scope(Category::default_order).get().await?;
```

`Category::reversed` is the other way round.

## Without a query

A loaded model knows its place:

```rust
android.is_leaf();
shop.is_root();
android.is_descendant_of(&shop);
shop.is_ancestor_of(&android);
android.is_child_of(&phones);
android.is_sibling_of(&iphone);
shop.descendant_count();
```

## By key

When all you have is a key from the address:

```rust
let breadcrumbs = Category::ancestors_of(id).await?;
let below = Category::descendants_of(id).await?;
let children = Category::children_of(id).await?;
let branch = Category::subtree_of(id).await?;
```

`branch` is the node with everything under it, [nested](building.md). When there is no such node, the error is
`NestedSetError::NodeNotFound`.

## As a condition

The tree mixes with other conditions through `&`, `|` and `!`:

```rust
let pro_phones = Category::query()
    .filter(Category::where_descendant_of(&phones) & Category::name.contains("Pro"))
    .get()
    .await?;
```

| Condition | What it finds |
|---|---|
| `where_descendant_of(&node)`, `where_descendant_or_self(&node)` | what is under `node`, without it or with it |
| `where_ancestor_of(&node)`, `where_ancestor_or_self(&node)` | what is above it |
| `where_child_of(&node)` | its children |
| `where_root()`, `where_has_parent()` | roots, and all but roots |
| `where_leaf()`, `where_has_children()` | nodes with nothing under them, and the rest |
