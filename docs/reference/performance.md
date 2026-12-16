---
title: Performance
summary: What reads and writes of a nested set cost on a tree of 100,000 nodes.
order: 4
---

# Performance

Reads stay under a few milliseconds as a tree grows. A change in the middle renumbers every node after it, and that is the
price of the fast reads.

A tree of 100,000 nodes, ten children for each, in Docker on a developer's machine. Yours will differ; look at the
proportions:

| Operation, 100,000 nodes | SQLite | PostgreSQL | MySQL |
|---|---|---|---|
| `children` | 0.18 ms | 0.35 ms | 0.47 ms |
| `ancestors` of a leaf | 0.15 ms | 0.40 ms | 0.51 ms |
| `with_ancestors` of 20 nodes | 0.24 ms | 0.56 ms | 0.62 ms |
| `descendants` of a second-level node: 1,110 rows | 2.1 ms | 2.1 ms | 2.7 ms |
| `descendants().count()` of a tenth of the tree | 0.62 ms | 1.9 ms | 3.2 ms |
| `create_child` in the middle of the tree | 75 ms | 560 ms | 420 ms |
| Move a 1,111-node subtree across the tree | 133 ms | 80–180 ms | 76 ms |
| `check_tree` | 261 ms | 159 ms | 160 ms |
| `fix_tree` on a table with only `parent_id` | 1.5 s | 4–6 s | 3.4 s |

MySQL was measured before version 0.2.2. A change in the middle of one large tree is somewhat slower there now.

Run them yourself with `cargo bench`, or on PostgreSQL with `NESTEDSET_BENCH_URL=postgres://...`.

## What helps

- A change near the end of a tree renumbers little, and adding a new root renumbers nothing.
- [Many small trees](../guide/several-trees.md) are cheap: a change touches only its own.
- PostgreSQL writes a new copy of each row it changes, so large trees that change often cost most there.
