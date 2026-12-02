# Changelog

All notable changes to this package are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the package follows
[Semantic Versioning](https://semver.org/).

## [0.1.0] - 2026-12-02

First release.

### Added

- `NestedSet` trait for Laravel Rust models, over `lft`, `rgt`, and `parent_id` columns.
- Creating: `create_root`, `create_child`, `create_first_child`, `create_before`,
  `create_after`, and whole trees with `create_tree` and `create_child_tree` from nested
  `NewNode`s.
- Moving a node with its subtree: `append_to`, `prepend_to`, `insert_before`, `insert_after`,
  `make_root`, `up`, `down`. Two `UPDATE`s per move, whatever the size of the subtree. Moving a
  node into its own subtree or into another tree fails with a `NestedSetError`.
- Deleting a node with its subtree: `delete_subtree`, which closes the gap in the bounds.
- Queries: `descendants`, `descendants_and_self`, `ancestors`, `ancestors_and_self`, `children`,
  `siblings`, `next_siblings`, `prev_siblings`, `next_sibling`, `prev_sibling`, `parent`,
  `depth`, `roots`, `leaves`, and the `default_order` and `reversed` scopes.
- Checks without a query: `is_root`, `is_leaf`, `is_descendant_of`, `is_ancestor_of`,
  `is_child_of`, `is_sibling_of`, `descendant_count`.
- `IntoTree`: `into_tree` nests a list of nodes into serializable `TreeNode`s with `depth` and
  `children`; `into_flat_tree` lists each node right before its children.
- `check_tree`, naming the broken nodes by kind, and `fix_tree`, which rebuilds every bound from
  `parent_id` (also to turn a `parent_id` table into a nested set).
- `Scope`: several independent trees in one table, such as menu items by `menu_id`.
- Every write runs in a transaction that locks its tree: an advisory lock on PostgreSQL, the
  roots' rows on MySQL and MariaDB, the write lock on SQLite.
- Migration helpers: `table.nested_set()`, `table.nested_set_scoped(..)`,
  `table.drop_nested_set()`.
- Tests on SQLite, PostgreSQL, and MySQL, including concurrent writers, and a property test of
  random operation sequences.

[0.1.0]: https://github.com/axvilab/laravel-nestedset-rs/releases/tag/v0.1.0
