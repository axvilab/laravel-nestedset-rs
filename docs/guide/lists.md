---
title: Products, breadcrumbs and counts
summary: Find the products of a category and all its subcategories, and load breadcrumbs and counts for a whole list at once.
order: 4
---

# Products, breadcrumbs and counts

## Products of a category and all below it

```rust
let phones_on_sale = Product::query()
    .filter(Category::where_in_subtree(&phones, Product::category_id) & Product::on_sale.eq(true))
    .order_by(Product::price.asc())
    .get()
    .await?;
```

`Product::category_id` is the column that points at the tree. The rest is your query.

## How many are in each

A menu such as "Phones (124)" needs one query for the whole list:

```rust
let menu = Category::roots()
    .get()
    .await?
    .with_subtree_counts_where(Product::category_id, Product::published.eq(true))
    .await?;

for entry in &menu {
    println!("{} ({})", entry.node.name, entry.count);
}
```

`with_subtree_counts(Product::category_id)` counts all of them.

## Breadcrumbs of every result

Search results often show where each category is. One query loads that for the whole list:

```rust
let results = Category::query()
    .filter(Category::name.contains(term))
    .limit(20)
    .get()
    .await?
    .with_ancestors()
    .await?;

for result in &results {
    let path: Vec<&str> = result.ancestors.iter().map(|node| node.name.as_str()).collect();
    println!("{} / {}", path.join(" / "), result.node.name);
}
```

`with_descendants()` loads what is under each node, already nested.

These methods come from `laravel_nestedset::LoadRelatives`. What they give goes to JSON as the model's own fields, with
`count`, `ancestors` or `children` beside them.
