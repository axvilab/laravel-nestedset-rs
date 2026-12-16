---
title: Nested set or something else
summary: A nested set compared with a plain parent_id and a closure table, and when to choose which.
order: 5
---

# Nested set or something else

There are three usual ways to keep a tree in a database:

| | Adjacency list (`parent_id` only) | Nested set (this package) | Closure table |
|---|---|---|---|
| Children | One query | One query | One query |
| Whole subtree, ancestors | Recursive CTE or one query per level | One indexed range query | One join |
| Insert | One row | One row plus shifting bounds to its right | One row plus one per ancestor |
| Move a subtree | One update | Two updates, touching the rows between old and new place | Delete and insert paths for the whole subtree |
| Extra storage | None | Two integers per row | One row per ancestor-descendant pair |
| Best for | Write-heavy trees, shallow reads | Read-heavy trees: categories, menus, breadcrumbs | Deep trees with frequent moves and reads |

Choose a nested set when pages read the tree all the time and people change it now and then. Keep a plain `parent_id` when
the tree is shallow or changes constantly.
