---
title: A tree for JSON and templates
summary: Nest a list of nodes under their parents, or keep it flat with depths for a select.
order: 5
---

# A tree for JSON and templates

A query gives a list. `into_tree` nests it:

```rust
let tree = Category::query().scope(Category::default_order).get().await?.into_tree();
```

It comes from `laravel_nestedset::IntoTree`. Return it from a route or give it to a template:

```json
[
  {
    "id": 1, "name": "Shop", "lft": 1, "rgt": 12, "parent_id": null, "depth": 0,
    "children": [
      { "id": 2, "name": "Phones", "depth": 1, "children": ["..."] }
    ]
  }
]
```

A node whose parent isn't in the list stands at the top, so a branch works too: `phones.descendants()` gives Android and
iPhone side by side.

## Flat, for a select

```rust
let options: Vec<(String, i64)> = Category::query()
    .get()
    .await?
    .into_flat_tree_with_depth()
    .into_iter()
    .map(|(node, depth)| (format!("{}{}", "— ".repeat(depth), node.name), node.id))
    .collect();
```

Each node stands just before its children, so the select reads as a tree. `into_flat_tree()` leaves the depths out.
