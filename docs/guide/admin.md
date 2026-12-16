---
title: Editing a tree in an admin panel
summary: Offer only the parents a node may have, and save a drag-and-drop tree in one call.
order: 6
---

# Editing a tree in an admin panel

## The parent select

A category can't go under itself. `allowed_parents` gives the rest:

```rust
let options: Vec<(String, i64)> = category
    .allowed_parents()
    .get()
    .await?
    .into_flat_tree_with_depth()
    .into_iter()
    .map(|(node, depth)| (format!("{}{}", "— ".repeat(depth), node.name), node.id))
    .collect();
```

If someone sends another key anyway, the move fails and nothing changes.

## Drag and drop

Tree editors send the new arrangement as nested keys:

```json
[{ "id": 1, "children": [{ "id": 3 }, { "id": 2 }] }, { "id": 4 }]
```

```rust
let items: Vec<Arrangement<i64>> = serde_json::from_str(&body)?;
Category::arrange(items).await?;
```

Everything is saved in one transaction. For one branch only, use `shop.arrange_children(items)`.

The editor may send just the part it changed: nodes it leaves out keep their parent and stand after the ones it lists. A key
that is listed twice or doesn't exist fails the call, and nothing changes.
