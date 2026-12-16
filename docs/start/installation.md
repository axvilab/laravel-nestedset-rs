---
title: Installation
summary: Add nested set trees to a Laravel Rust application.
order: 1
---

# Installation

You need Laravel Rust 0.4 and Rust 1.99 or later.

```toml
[dependencies]
laravel-nestedset = "0.5"
```

It uses the database driver your application has on `laravel-rust`. On MySQL and MariaDB turn on one feature more:

```toml
laravel-nestedset = { version = "0.5", features = ["mysql"] }
```

With it, people who change neighbouring trees at the same moment don't stop each other. [Why](../reference/concurrency.md).

Nothing has to be registered. A provider is there only for
[the console commands](../reference/checking.md#from-the-console).

Next: [the first tree](first-tree.md).
