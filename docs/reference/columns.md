---
title: Other columns and keys
summary: Use your own column names or UUID keys with a nested set.
order: 2
---

# Other columns and keys

## Names of your own

The three columns may have any names. Map the fields, and return them from `lft_column`, `rgt_column` and
`parent_column` as usual:

```rust
#[model]
pub struct Section {
    pub id: i64,
    #[column("_lft")]
    pub lft: i64,
    #[column("_rgt")]
    pub rgt: i64,
    pub parent_id: Option<i64>,
}
```

## UUID keys

In the migration write `table.nested_set_uuid()` in place of `table.nested_set()`. In the model `parent_id` is an
`Option<Uuid>`.

Whole-number keys are somewhat faster: ancestors are found by key, level by level, and `fix_tree` and `arrange` write many rows
at once.
