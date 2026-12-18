<p align="center">
  <img src="https://raw.githubusercontent.com/axvilab/laravel-nestedset-rs/main/assets/logo.png" alt="laravel-nestedset" width="128">
</p>

# laravel-nestedset

[![Crates.io](https://img.shields.io/crates/v/laravel-nestedset.svg)](https://crates.io/crates/laravel-nestedset)
[![Docs.rs](https://docs.rs/laravel-nestedset/badge.svg)](https://docs.rs/laravel-nestedset)
[![CI](https://github.com/axvilab/laravel-nestedset-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/axvilab/laravel-nestedset-rs/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

Trees for [Laravel Rust](https://crates.io/crates/laravel-rust) models: product categories, site menus, comment
threads, org charts. Everything below a node, or everything above it, is one query, however deep the tree, and
people who change it at the same moment can't break it.

```rust
let breadcrumbs = android.ancestors().get().await?;
let everything_below = shop.descendants().get().await?;
phones.append_to(&laptops).await?;
```

## Features

- Ancestors, descendants, children and siblings as ordinary queries, and as conditions in any query
- Create, move, copy and delete whole branches
- Nested trees for JSON and templates, flat ones for a select
- Breadcrumbs and product counts for a whole list without N+1 queries
- Addresses such as `shop/phones/android`
- A drag-and-drop editor saved in one call
- Several trees in one table, a stored depth, UUID keys
- Console commands that check and repair a tree
- SQLite, PostgreSQL, MySQL and MariaDB

## Installation

```toml
[dependencies]
laravel-nestedset = "0.5"
```

On MySQL and MariaDB add `features = ["mysql"]`. Then add the columns in a migration:

```rust
tx.schema()
    .create("categories", |table| {
        table.id();
        table.string("name");
        table.nested_set();
        table.timestamps();
    })
    .await?;
```

and name them in the model:

```rust
impl NestedSet for Category {
    fn lft_column() -> Column<Self, i64> {
        Category::lft
    }

    fn rgt_column() -> Column<Self, i64> {
        Category::rgt
    }

    fn parent_column() -> Column<Self, Option<i64>> {
        Category::parent_id
    }
}
```

[The first tree](https://github.com/axvilab/laravel-nestedset-rs/blob/main/docs/start/first-tree.md) goes on from here.

## Documentation

- [Start](https://github.com/axvilab/laravel-nestedset-rs/blob/main/docs/index.md)
- [Reading a tree](https://github.com/axvilab/laravel-nestedset-rs/blob/main/docs/guide/reading.md)
- [A tree for JSON and templates](https://github.com/axvilab/laravel-nestedset-rs/blob/main/docs/guide/building.md)
- [Editing a tree in an admin panel](https://github.com/axvilab/laravel-nestedset-rs/blob/main/docs/guide/admin.md)
- [Performance](https://github.com/axvilab/laravel-nestedset-rs/blob/main/docs/reference/performance.md)
- [Every page](https://github.com/axvilab/laravel-nestedset-rs/tree/main/docs)

## Testing

Tests run in Docker; nothing gets installed on the host. `run.sh` runs a command in `rust:1.99`
with rustfmt and clippy added. SQLite runs in memory:

```shell
./run.sh cargo test
```

PostgreSQL and MySQL run from `docker-compose.yml`:

```shell
docker compose up -d
DATABASE_ENV="-e NESTEDSET_TEST_POSTGRES_URL=postgres://postgres:secret@127.0.0.1:55432/postgres \
  -e NESTEDSET_TEST_MYSQL_URL=mysql://root:secret@127.0.0.1:53306/nestedset" \
  ./run.sh cargo test --features postgres,mysql
```

## Support

If laravel-nestedset saves you time, you can support its development by getting one of my books. They're about Rust and Laravel Rust, written for Laravel developers: [axvi.dev/books](https://axvi.dev/books).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion
in this crate by you, as defined in the Apache-2.0 license, shall be dual licensed as above,
without any additional terms or conditions.

---

Made by [AxVi](https://axvi.dev) · part of [AxViLab](https://github.com/axvilab)
