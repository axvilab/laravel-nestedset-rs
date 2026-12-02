//! Benchmarks on trees of 10,000 and 100,000 nodes: ten children per node, five or six levels.
//!
//! SQLite by default. Set `NESTEDSET_BENCH_URL` to run them on another database, such as
//! `postgres://postgres:secret@127.0.0.1:55432/postgres`.

use std::hint::black_box;
use std::time::{Duration, Instant};

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, values};
use laravel::model::{Column, model};
use laravel::testing::prelude::*;
use laravel_nestedset::{LoadRelatives, NestedSet, NestedSetBlueprint};

#[model]
pub struct Category {
    pub id: i64,
    pub name: String,
    #[default]
    pub lft: i64,
    #[default]
    pub rgt: i64,
    pub parent_id: Option<i64>,
}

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

const SIZES: [i64; 2] = [10_000, 100_000];

fn app(size: i64) -> Application {
    let url = std::env::var("NESTEDSET_BENCH_URL")
        .unwrap_or_else(|_| format!("sqlite:///tmp/nestedset-bench-{size}.sqlite?mode=rwc"));
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", ConnectionConfig::new(url));
        })
        .create()
}

/// The bounds of a complete tree with ten children per node: node `i`'s parent is `(i - 1) / 10`.
fn bounds(size: i64) -> Vec<(i64, i64, Option<i64>)> {
    let count = usize::try_from(size).unwrap();
    let mut children = vec![Vec::new(); count];
    for index in 1..count {
        children[(index - 1) / 10].push(index);
    }
    let mut result = vec![(0, 0, None); count];
    let mut bound = 0;
    let mut stack = vec![(0, false)];
    while let Some((index, done)) = stack.pop() {
        bound += 1;
        if done {
            result[index].1 = bound;
            continue;
        }
        result[index].0 = bound;
        let parent = (index > 0).then(|| i64::try_from((index - 1) / 10 + 1).unwrap());
        result[index].2 = parent;
        stack.push((index, true));
        stack.extend(children[index].iter().rev().map(|&child| (child, false)));
    }
    result
}

async fn seed(size: i64) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    connection.schema().drop_if_exists("categories").await?;
    connection
        .schema()
        .create("categories", |table| {
            table.id();
            table.string("name");
            table.nested_set();
        })
        .await?;
    let rows: Vec<_> = bounds(size)
        .into_iter()
        .zip(1_i64..)
        .map(|((lft, rgt, parent_id), id)| values! { id: id, name: format!("Node {id}"), lft: lft, rgt: rgt, parent_id: parent_id })
        .collect();
    for chunk in rows.chunks(400) {
        db::table("categories").insert(chunk.to_vec()).await?;
    }
    // The rows carry their ids, so PostgreSQL's sequence has to catch up for later inserts.
    if connection.driver() == db::Driver::Postgres {
        db::query!("SELECT setval(pg_get_serial_sequence('categories', 'id'), (SELECT MAX(id) FROM categories))")
            .select()
            .await?;
    }
    // Fresh tables have no planner statistics yet; a real database does.
    if matches!(connection.driver(), db::Driver::MySql | db::Driver::MariaDb) {
        db::query!("ANALYZE TABLE categories").select().await?;
    } else {
        db::query!("ANALYZE categories").statement().await?;
    }
    Ok(())
}

/// Runs `op` `iters` times in the application and returns the time it took.
fn timed<F>(runtime: &tokio::runtime::Runtime, app: &Application, iters: u64, op: F) -> Duration
where
    F: AsyncFn(u64) -> laravel::Result<()>,
{
    runtime
        .block_on(app.scope(async || {
            let start = Instant::now();
            for iter in 0..iters {
                op(iter).await?;
            }
            Ok::<_, laravel::Error>(start.elapsed())
        }))
        .expect("the benchmark runs")
}

fn benches(c: &mut Criterion) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut group = c.benchmark_group("nestedset");
    group.sample_size(10).measurement_time(Duration::from_secs(5));

    for size in SIZES {
        let app = app(size);
        runtime.block_on(app.scope(async || seed(size).await)).unwrap();
        let find = |id: i64| async move { Ok::<_, laravel::Error>(Category::find(id).await?.unwrap()) };

        // Node 2 is the first child of the root: a tenth of the tree.
        group.bench_function(BenchmarkId::new("descendants count of a tenth", size), |b| {
            b.iter_custom(|iters| {
                timed(&runtime, &app, iters, async |_| {
                    let node = find(2).await?;
                    black_box(node.descendants().count().await?);
                    Ok(())
                })
            });
        });
        group.bench_function(BenchmarkId::new("descendants of a second-level node", size), |b| {
            b.iter_custom(|iters| {
                timed(&runtime, &app, iters, async |_| {
                    let node = find(12).await?;
                    black_box(node.descendants().get().await?);
                    Ok(())
                })
            });
        });
        group.bench_function(BenchmarkId::new("with_ancestors of 20 leaves", size), |b| {
            b.iter_custom(|iters| {
                timed(&runtime, &app, iters, async |_| {
                    let leaves = Category::query().filter(Category::id.gt(size - 20)).get().await?;
                    black_box(leaves.with_ancestors().await?);
                    Ok(())
                })
            });
        });
        group.bench_function(BenchmarkId::new("ancestors of a leaf", size), |b| {
            b.iter_custom(|iters| {
                timed(&runtime, &app, iters, async |_| {
                    let node = find(size).await?;
                    black_box(node.ancestors().get().await?);
                    Ok(())
                })
            });
        });
        group.bench_function(BenchmarkId::new("children", size), |b| {
            b.iter_custom(|iters| {
                timed(&runtime, &app, iters, async |_| {
                    let node = find(2).await?;
                    black_box(node.children().get().await?);
                    Ok(())
                })
            });
        });
        // A child in the middle of the tree shifts the bounds of about half the rows.
        group.bench_function(BenchmarkId::new("create child in the middle", size), |b| {
            b.iter_custom(|iters| {
                timed(&runtime, &app, iters, async |_| {
                    let mut parent = find(6).await?;
                    black_box(parent.create_child(Category::create().name("New")).await?);
                    Ok(())
                })
            });
        });
        // Node 12 is on the second level: 111 nodes below it in the small tree, 1,110 in the large
        // one. It moves between two far parents and back.
        group.bench_function(BenchmarkId::new("move a second-level subtree", size), |b| {
            b.iter_custom(|iters| {
                timed(&runtime, &app, iters, async |iter| {
                    let mut node = find(12).await?;
                    let target = find(if iter % 2 == 0 { 10 } else { 2 }).await?;
                    node.append_to(&target).await?;
                    Ok(())
                })
            });
        });
        group.bench_function(BenchmarkId::new("check_tree", size), |b| {
            b.iter_custom(|iters| {
                timed(&runtime, &app, iters, async |_| {
                    black_box(Category::check_tree().await?);
                    Ok(())
                })
            });
        });
        group.bench_function(BenchmarkId::new("fix_tree on a valid tree", size), |b| {
            b.iter_custom(|iters| {
                timed(&runtime, &app, iters, async |_| {
                    black_box(Category::fix_tree().await?);
                    Ok(())
                })
            });
        });

        // Rebuilding every bound is a one-off job: time it once instead of sampling.
        let elapsed = timed(&runtime, &app, 1, async |_| {
            db::query!("UPDATE categories SET lft = 0, rgt = 0").update().await?;
            let changed = Category::fix_tree().await?;
            assert_eq!(changed, Category::query().count().await?);
            Ok(())
        });
        println!("nestedset/fix_tree from parent_id only/{size}: {elapsed:?} (one run)");
    }
    group.finish();
}

criterion_group!(tree, benches);
criterion_main!(tree);
