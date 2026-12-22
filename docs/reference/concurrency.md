---
title: Changes at the same moment
summary: How a tree stays right when many people change it at once, on each database.
order: 3
---

# Changes at the same moment

Every change runs in a transaction and first locks the tree it is about. Under the lock it reads the numbers again, so an
old model in your hands can't put a node in the wrong place.

| Database | The lock |
|---|---|
| PostgreSQL | an advisory lock for each tree |
| MySQL, MariaDB | a named lock for each tree, with the `mysql` feature |
| SQLite | the database's write lock |

[Trees that share a table](../guide/several-trees.md) don't wait for each other. New roots do, across the whole table,
unless `create_root_in` names their tree.

## MySQL and MariaDB

```toml
laravel-nestedset = { version = "0.6", features = ["mysql"] }
```

MySQL's row locks also cover the space beside a tree, so people writing in two neighbouring trees could stop each other with
a deadlock. The feature takes a named lock instead and touches rows by key. Without it the tree still stays right, but such
deadlocks can happen.

The locks need a few connections of their own, beside your pool.

## How it is tested

Many writers at once, on all three databases, and random runs of every operation with the tree checked after each.
