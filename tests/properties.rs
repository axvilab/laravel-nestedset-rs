mod support;

use laravel::config::database::ConnectionConfig;
use laravel_nestedset::NestedSet;
use proptest::prelude::*;
use proptest::sample::Index;

use crate::support::{Folder, app, assert_valid, create_tables};

/// One random operation on the nodes the table holds when it runs.
#[derive(Debug, Clone)]
enum Op {
    CreateRoot,
    CreateChild(Index),
    CreateFirstChild(Index),
    CreateAfter(Index),
    AppendTo(Index, Index),
    InsertBefore(Index, Index),
    InsertAfter(Index, Index),
    MakeRoot(Index),
    Up(Index, u64),
    Down(Index, u64),
    DeleteSubtree(Index),
    CopyTo(Index, Index),
    CopyAsRoot(Index),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        Just(Op::CreateRoot),
        any::<Index>().prop_map(Op::CreateChild),
        any::<Index>().prop_map(Op::CreateFirstChild),
        any::<Index>().prop_map(Op::CreateAfter),
        (any::<Index>(), any::<Index>()).prop_map(|(a, b)| Op::AppendTo(a, b)),
        (any::<Index>(), any::<Index>()).prop_map(|(a, b)| Op::InsertBefore(a, b)),
        (any::<Index>(), any::<Index>()).prop_map(|(a, b)| Op::InsertAfter(a, b)),
        any::<Index>().prop_map(Op::MakeRoot),
        (any::<Index>(), 1..3_u64).prop_map(|(a, by)| Op::Up(a, by)),
        (any::<Index>(), 1..3_u64).prop_map(|(a, by)| Op::Down(a, by)),
        any::<Index>().prop_map(Op::DeleteSubtree),
        (any::<Index>(), any::<Index>()).prop_map(|(a, b)| Op::CopyTo(a, b)),
        any::<Index>().prop_map(Op::CopyAsRoot),
    ]
}

/// Whether moving `node` next to or into `target` must fail: `target` is `node` or below it.
fn inside(target: &Folder, node: &Folder) -> bool {
    target.lft >= node.lft && target.lft <= node.rgt
}

async fn apply(op: &Op, step: usize) -> laravel::Result<()> {
    let nodes = Folder::query().get().await?;
    let name = format!("Node {step}");
    if nodes.is_empty() {
        Folder::create_root(Folder::create().name(name)).await?;
        return Ok(());
    }
    let pick = |index: &Index| nodes[index.index(nodes.len())].clone();
    match op {
        Op::CreateRoot => drop(Folder::create_root(Folder::create().name(name)).await?),
        Op::CreateChild(a) => drop(pick(a).create_child(Folder::create().name(name)).await?),
        Op::CreateFirstChild(a) => drop(pick(a).create_first_child(Folder::create().name(name)).await?),
        Op::CreateAfter(a) => drop(pick(a).create_after(Folder::create().name(name)).await?),
        Op::AppendTo(a, b) | Op::InsertBefore(a, b) | Op::InsertAfter(a, b) => {
            let (mut node, target) = (pick(a), pick(b));
            let result = match op {
                Op::AppendTo(..) => node.append_to(&target).await,
                Op::InsertBefore(..) => node.insert_before(&target).await,
                _ => node.insert_after(&target).await,
            };
            assert_eq!(result.is_err(), inside(&target, &pick(a)), "{op:?}: {result:?}");
        }
        Op::MakeRoot(a) => pick(a).make_root().await?,
        Op::Up(a, by) => drop(pick(a).up(*by).await?),
        Op::Down(a, by) => drop(pick(a).down(*by).await?),
        Op::DeleteSubtree(a) => drop(pick(a).delete_subtree().await?),
        Op::CopyTo(a, b) => drop(pick(a).copy_to(&pick(b)).await?),
        Op::CopyAsRoot(a) => drop(pick(a).copy_as_root().await?),
    }
    Ok(())
}

async fn run(ops: Vec<Op>) -> laravel::Result<()> {
    let mut connection = ConnectionConfig::new("sqlite::memory:");
    connection.max_connections = 1;
    app(connection)
        .scope(async || {
            create_tables().await?;
            for (step, op) in ops.iter().enumerate() {
                apply(op, step).await?;
                let nodes = Folder::query().get().await?;
                assert_valid(&nodes);
                for node in &nodes {
                    let depth = Folder::query().filter(Folder::where_ancestor_of(node)).count().await?;
                    assert_eq!(
                        u64::try_from(node.depth).unwrap(),
                        depth,
                        "the depth of {} after {op:?}",
                        node.name
                    );
                }
                let report = Folder::check_tree().await?;
                assert!(!report.is_broken(), "after {op:?}: {report:?}");
                assert_eq!(Folder::fix_tree().await?, 0, "after {op:?} the tree needs no fixing");
            }
            Ok(())
        })
        .await
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn random_operations_keep_the_tree_valid(ops in prop::collection::vec(op(), 1..40)) {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        runtime.block_on(run(ops)).map_err(|error| TestCaseError::fail(error.to_string()))?;
    }
}
