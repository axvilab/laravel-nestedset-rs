---
title: Laravel Nested Set
summary: Trees for Laravel Rust models, such as categories, menus and comment threads, read with one query.
order: 1
---

# Laravel Nested Set

Trees for Laravel Rust models: product categories, site menus, comment threads, org charts.

```rust
let breadcrumbs = android.ancestors().get().await?;
let everything_below = shop.descendants().get().await?;
phones.append_to(&laptops).await?;
```

Everything below a node, or everything above it, is one query, however deep the tree. A node moves with all that is under
it. Two people who change a tree at once can't break it.

## What it does

- [Reads](guide/reading.md) ancestors, descendants, children and siblings as ordinary queries.
- [Creates](guide/creating.md), [moves](guide/moving.md), copies and deletes whole branches.
- [Builds a tree](guide/building.md) for JSON, a template or a select.
- [Saves a drag-and-drop editor](guide/admin.md) in one call.
- [Finds a node by its address](guide/paths.md), such as `shop/phones/android`.
- Keeps [several trees in one table](guide/several-trees.md), such as one menu for each site.
- [Checks and repairs](reference/checking.md) a tree that somebody broke with plain SQL.

It works on SQLite, PostgreSQL, MySQL and MariaDB.

## When to choose it

A nested set reads fast and pays for it on writes. It suits trees that every page reads and an editor changes now and
then: categories, menus, documentation. For a tree that changes all the time, see
[the comparison](reference/choosing.md).

## Begin here

[Install it](start/installation.md) and [make the first tree](start/first-tree.md).
