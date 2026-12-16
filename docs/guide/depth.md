---
title: The depth of a node
summary: Store how deep each node is, to filter a tree by level.
order: 9
---

# The depth of a node

`node.depth()` works out the level with a query. To filter by it, such as the top two levels of a menu, keep it in a
column:

```rust
table.nested_set();
table.nested_set_depth();
```

Name the column in the model:

```rust
fn depth_column() -> Option<Column<Self, i64>> {
    Some(Folder::depth)
}
```

```rust
let top_two_levels = Folder::query()
    .filter(Folder::depth.le(1))
    .scope(Folder::default_order)
    .get()
    .await?;
```

Roots have depth 0. Every create and move keeps the column right, and `node.depth()` needs no query any more.

If the table already had rows, run [`fix_tree`](../reference/checking.md) once to fill it.
