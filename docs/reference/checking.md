---
title: Checking and repairing
summary: Find and repair a broken tree from code or the console, and turn a parent_id table into a tree.
order: 1
---

# Checking and repairing

The package keeps a tree right. Plain SQL, or the model's own `delete`, can break it.

## From the console

Name your models in `src/app.rs`:

```rust
providers.add(NestedSetServiceProvider::new().model::<Category>().model::<MenuItem>());
```

```shell
laravel nestedset:check
laravel nestedset:fix categories
```

`nestedset:check` looks at every named table and exits with `1` when a tree is broken, so it fits a deploy script or a
scheduled task. Both take a table's name.

## From code

```rust
let report = Category::check_tree().await?;
if report.is_broken() {
    let changed = Category::fix_tree().await?;
}
```

The report has the keys of the broken nodes:

| Field | What is wrong |
|---|---|
| `oddness` | their numbers make no sense |
| `duplicates` | two nodes have the same number |
| `wrong_parent` | `parent_id` says one thing, the numbers another |
| `missing_parent` | `parent_id` points at nothing |

`fix_tree` numbers everything again by `parent_id`, in one transaction, and says how many rows it changed. Siblings keep
their order. A node whose parent is gone becomes a root.

## An existing table

A table with `parent_id` becomes a tree the same way. Add the two other columns, then run `fix_tree` once:

```rust
table.big_integer("lft").default(0);
table.big_integer("rgt").default(0);
```
