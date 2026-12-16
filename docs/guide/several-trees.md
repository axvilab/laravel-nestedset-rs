---
title: Several trees in one table
summary: Keep independent trees in one table, such as the menus of a site, each with its own order and lock.
order: 8
---

# Several trees in one table

A site has a header menu and a footer menu. Both live in `menu_items`, told apart by `menu_id`:

```rust
tx.schema()
    .create("menu_items", |table| {
        table.id();
        table.foreign_id("menu_id");
        table.string("title");
        table.nested_set_scoped(&["menu_id"]);
    })
    .await?;
```

Say the same in the model, beside its three columns:

```rust
fn scope(&self) -> Scope<Self> {
    Scope::new().by(MenuItem::menu_id, &self.menu_id)
}
```

```rust
let mut header = MenuItem::create_root(MenuItem::create().menu_id(1).title("Header")).await?;
header.create_child(MenuItem::create().menu_id(1).title("Blog")).await?;
```

From here each menu is a tree of its own. A node's queries stay inside it, and changing one menu doesn't hold up the
other. A node can be copied into another tree, but not moved there.

**`MenuItem::roots()` and `MenuItem::query()` still see the whole table.** Filter them by `menu_id`.

## Many small trees

When every post or thread has its own tree, name the tree as you make its root:

```rust
let root = MenuItem::create_root_in(
    Scope::new().by(MenuItem::menu_id, &menu_id),
    MenuItem::create().title("Footer"),
)
.await?;
```

Only that tree is locked then. `create_root` learns the tree from the new row, so it holds up new roots of the whole
table.
