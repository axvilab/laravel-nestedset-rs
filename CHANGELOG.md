# Changelog

All notable changes to this package are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the package follows
[Semantic Versioning](https://semver.org/).

## [0.7.0] - 2026-12-27

### Changed

- Laravel Rust 0.7 is required.

## [0.6.0] - 2026-12-22

### Changed

- Laravel Rust 0.5 is required.

## [0.5.1] - 2026-12-17

### Changed

- The documentation is in pages, in `docs/`, and the README is a short start. A test checks the code
  they show.

## [0.5.0] - 2026-12-16

### Changed

- Requires Laravel Rust 0.4. Applications on 0.3 stay on laravel-nestedset 0.4.
- On SQLite a write no longer runs a statement of its own to take the write lock: Laravel starts
  its transactions with `BEGIN IMMEDIATE`.

## [0.4.0] - 2026-12-09

### Changed

- Requires Laravel Rust 0.3. Applications on 0.2 stay on laravel-nestedset 0.3.
- MySQL and MariaDB with the `mysql` feature: the session that holds a tree's named locks now
  comes from Laravel's own database layer.

## [0.3.0] - 2026-12-04

### Changed

- Requires `laravel-rust` 0.2. Applications on 0.1 stay on laravel-nestedset 0.2.

## [0.2.3] - 2026-12-03

### Fixed

- MySQL and MariaDB with the `mysql` feature: two writes to one tree inside a transaction of the
  caller's, such as two replies in one comment thread, waited for each other until the lock
  timeout, because each write took its locks on a session of its own. The writes on one
  transaction connection now share a session, where `GET_LOCK` is re-entrant. Each write
  releases exactly the locks it took once the outermost transaction commits, or in the
  background after a rollback, and the session goes back to its pool when the last write is done.

## [0.2.2] - 2026-12-03

### Fixed

- MySQL and MariaDB: a new root created by `create_root` at the same time as a child of its tree
  could take the bounds the child had just shifted, leaving two nodes with the same bounds. The
  last bound is now read from the latest rows: the query builder drops `FOR UPDATE` from
  aggregates such as `max`, so the read used a snapshot from before the tree's lock.
- MySQL and MariaDB: writers in neighbouring trees of a scoped table, such as replies in one
  comment thread and new threads beside it, deadlocked on the gap locks of the index. With the
  `mysql` feature, a write now takes a named lock per tree (`GET_LOCK`) on a session of the
  package's own pool, holds it until the outermost transaction commits, and reads and writes rows
  by primary key, which locks no gaps. A rolled-back write closes its session, so no lock stays
  behind.

### Added

- `copy_to` and `copy_as_root`: copy a node with its whole subtree, also into another tree of a
  scoped table, with a new `TreeChange::Copied` event.
- Moves, deletes, copies, `arrange`, and `fix_tree` run again by themselves after a deadlock, up
  to three times; inside a transaction of the caller's they run once.
- Benchmarks on MySQL, and a test of writers in one tree beside new neighbouring trees, twenty
  rounds on each database.

## [0.2.1] - 2026-12-02

### Added

- `create_root_in`: a new root in a tree whose scope is known up front, locking only that tree
  instead of the roots of the whole table. For tables with many trees that get new roots often,
  such as one tree per comment thread.
- `where_in_subtree`: a condition on another model's query, matching the rows that point at a node
  or at any node below it, such as the products of a category and its subcategories.
- `with_subtree_counts` and `with_subtree_counts_where` on lists: each node with a count of those
  rows, in one query (`WithCount`).
- Slug paths: `path`, `find_by_path`, and `find_by_path_below`.
- `allowed_parents`: the nodes a node may move under, for the parent select of a form, and
  `into_flat_tree_with_depth` to indent it.
- `TreeChanged` (with `TreeChange`): an event every write dispatches once it commits.
- `table.nested_set_uuid()` for models with UUID keys.

### Changed

- Descendant queries bound the left bound on both sides, so the database reads just the
  subtree's part of the index instead of every node to its right.
- With integer keys, ancestor queries and `with_ancestors` follow `parent_id` with a recursive
  query: one index lookup per level instead of a scan of every node to the left.
- Tests run inserts, moves, and deletes at once on all three databases.
- With integer keys, `fix_tree` and `arrange` write a thousand rows per `UPDATE`: rebuilding a
  100,000-node table on PostgreSQL went from 16.6 to 4 seconds.
- New roots read the tree's last bound from its roots only.
- On MySQL and MariaDB, new roots take turns on a named lock, so two new trees no longer deadlock
  on the same gap of the index.
- The license notice matches the other AxViLab crates.

## [0.2.0] - 2026-12-02

### Added

- Tree conditions for any query, combinable with `&`, `|`, and `!`: `where_descendant_of`,
  `where_descendant_or_self`, `where_ancestor_of`, `where_ancestor_or_self`, `where_child_of`,
  `where_root`, `where_has_parent`, `where_leaf`, `where_has_children`.
- Loading by key: `ancestors_of`, `ancestors_and_self_of`, `descendants_of`,
  `descendants_and_self_of`, `children_of`, and `subtree_of`, which nests the subtree.
- `LoadRelatives` for lists: `with_ancestors` and `with_descendants` load the relatives of every
  node with one query.
- `arrange` and `arrange_children`: rearrange a tree from a nested list of keys, such as the
  JSON a drag-and-drop editor sends (`Arrangement`).
- An optional depth column: `depth_column`, `table.nested_set_depth()`. Writes keep it current,
  `depth()` reads it, and `check_tree` (`wrong_depth`) and `fix_tree` check and repair it.
- `NestedSetServiceProvider` with the `nestedset:check` and `nestedset:fix` console commands.
- `Scope::condition`.
- Criterion benchmarks on 10,000 and 100,000 nodes, and a SQLite test with a pool of
  concurrent writers.

### Changed

- Opening or closing a gap in the bounds is one `UPDATE` instead of two: inserts in the middle of
  a large tree are about a third faster.
- `create_root` places the new root with a plain query, so the model's `updating` hook and
  `Updated` event no longer run for it.
- The package is dual licensed under MIT or Apache-2.0, as is usual for Rust crates.
- `TreeReport` is `#[non_exhaustive]`.
- Every example in the API documentation compiles.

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

[0.3.0]: https://github.com/axvilab/laravel-nestedset-rs/releases/tag/v0.3.0
[0.2.3]: https://github.com/axvilab/laravel-nestedset-rs/releases/tag/v0.2.3
[0.2.2]: https://github.com/axvilab/laravel-nestedset-rs/releases/tag/v0.2.2
[0.2.1]: https://github.com/axvilab/laravel-nestedset-rs/releases/tag/v0.2.1
[0.2.0]: https://github.com/axvilab/laravel-nestedset-rs/releases/tag/v0.2.0
[0.1.0]: https://github.com/axvilab/laravel-nestedset-rs/releases/tag/v0.1.0
