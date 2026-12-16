---
title: Creating nodes
summary: Put a new node, or a whole branch at once, anywhere in a tree.
order: 1
---

# Creating nodes

```rust
let mut phones = shop.create_child(Category::create().name("Phones")).await?;
```

| Method | Where the new node goes |
|---|---|
| `Category::create_root(create)` | after the last root |
| `node.create_child(create)` | last under `node` |
| `node.create_first_child(create)` | first under `node` |
| `node.create_before(create)` | just before `node`, beside it |
| `node.create_after(create)` | just after `node`, beside it |

Each takes the model's own builder, so required columns, hooks and events work as always.

`node` is read again afterwards. Other models you hold, such as its parent, still have their old numbers: load them again
before you ask them about the tree.

## A whole branch

```rust
let mut shop = Category::create_tree(
    NewNode::new(Category::create().name("Shop")).children([
        NewNode::new(Category::create().name("Phones")).children([
            NewNode::new(Category::create().name("Android")),
            NewNode::new(Category::create().name("iPhone")),
        ]),
        NewNode::new(Category::create().name("Laptops")),
    ]),
)
.await?;
```

Under a node that exists:

```rust
shop.create_child_tree(NewNode::new(Category::create().name("Audio"))).await?;
```
