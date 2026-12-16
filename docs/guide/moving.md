---
title: Moving, copying and deleting
summary: Move, copy or delete a node together with everything under it.
order: 2
---

# Moving, copying and deleting

A node always goes with everything under it.

## Move

```rust
phones.append_to(&laptops).await?;
phones.prepend_to(&laptops).await?;
phones.insert_before(&tablets).await?;
phones.insert_after(&tablets).await?;
phones.make_root().await?;
```

| Method | Where the node goes |
|---|---|
| `append_to(&node)` | last under `node` |
| `prepend_to(&node)` | first under `node` |
| `insert_before(&node)`, `insert_after(&node)` | beside `node` |
| `make_root()` | to the top, after the last root |

Up and down among its neighbours, for arrows in an admin panel:

```rust
tablets.up(1).await?;
tablets.down(2).await?;
```

Both answer whether the node moved.

A node can't go under itself: the move fails with `NestedSetError::MoveIntoOwnSubtree` and nothing changes.

## Copy

```rust
let copy = phones.copy_to(&laptops).await?;
let template = phones.copy_as_root().await?;
```

Every column is copied but the key and the timestamps. The copies are made one by one, so the model's hooks and events
run for each.

## Delete

```rust
let deleted = phones.delete_subtree().await?;
```

It answers how many rows are gone.

**Don't use the model's own `delete` on a node.** It leaves the children without a parent and a hole in the numbers. If that
has happened, [repair the tree](../reference/checking.md).

The rows go with one query, so the model's hooks and events don't run for them.
[`TreeChanged`](events.md) does.
