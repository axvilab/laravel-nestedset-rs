---
title: When a tree changes
summary: Listen for changes of a tree, for example to drop a cached menu.
order: 10
---

# When a tree changes

Every change sends `TreeChanged` once it is saved. A cached menu can be dropped then:

```rust
#[listener]
async fn forget_the_menu(event: Event<TreeChanged>) {
    if event.is_for::<Category>() {
        // …
    }
}
```

`event.change` says what happened: `Created`, `Moved`, `Copied`, `Deleted`, `Arranged` or `Fixed`. `event.key` is there
when it was about one node.
