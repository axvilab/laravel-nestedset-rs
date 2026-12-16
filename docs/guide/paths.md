---
title: Addresses from a tree
summary: Make addresses such as shop/phones/android from a tree, and find a node by one.
order: 7
---

# Addresses from a tree

Give the model a `slug` column, and build the path from it:

```rust
let address = android.path(Category::slug, "/").await?;
let title = android.path(Category::name, " › ").await?;
```

The first is `shop/phones/android`, the second `Shop › Phones › Android`.

## Find a node by it

```rust
let found = Category::find_by_path(Category::slug, "shop/phones/android").await?;
let below = shop.find_by_path_below(Category::slug, "phones/android").await?;
```

One query reads the nodes whose slugs are in the path, and they must lead from a root down to the last. A wrong part
anywhere gives `None`.
