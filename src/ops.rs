//! The writes: inserting, moving, and deleting nodes, each in a transaction that locks the tree.

use laravel::db::sqlx::AssertSqlSafe;
use laravel::db::{self, AnyConnection, Driver, IntoExpr, Values, col};

/// How many times a write without a create runs again after a deadlock.
pub(crate) const ATTEMPTS: u32 = 3;
use std::collections::HashMap;

use laravel::model::{__query, CreateBuilder, Model, Replica};

use crate::error::NestedSetError;
use crate::event::{TreeChange, changed};
use crate::locks::Locks;
use crate::node::NestedSet;
use crate::scope::Scope;

/// Where a new node goes, next to an existing one.
#[derive(Clone, Copy, Debug)]
pub(crate) enum NewPlace {
    FirstChild,
    LastChild,
    Before,
    After,
}

/// Where an existing node moves.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Place {
    Root,
    FirstChild,
    LastChild,
    Before,
    After,
}

/// The connection the model's queries run on.
pub(crate) fn connection<M: Model>() -> laravel::Result<AnyConnection> {
    match M::META.connection {
        Some(name) => db::connection(name),
        None => db::default_connection(),
    }
}

/// Reads the node with `key`, failing when there's no such node.
pub(crate) async fn find<M: NestedSet>(key: &M::Key) -> laravel::Result<M> {
    let node = __query::<M>().filter(M::META.key.eq(key.clone())).first().await?;
    Ok(node.ok_or_else(|| NestedSetError::NodeNotFound {
        model: M::META.name,
        key: key.to_string(),
    })?)
}

/// Reads the node with `key` again inside a write, locking its row by key, so it's the latest
/// committed version; fails when the node no longer exists.
async fn reload<M: NestedSet>(key: &M::Key) -> laravel::Result<M> {
    let node = __query::<M>()
        .filter(M::META.key.eq(key.clone()))
        .lock_for_update()
        .first()
        .await?;
    Ok(node.ok_or_else(|| NestedSetError::NodeNotFound {
        model: M::META.name,
        key: key.to_string(),
    })?)
}

/// Reads `node` again from the database.
pub(crate) async fn reload_fresh<M: NestedSet>(node: &M) -> laravel::Result<M> {
    reload::<M>(node.node_key()).await
}

pub(crate) async fn create_root<M: NestedSet>(create: CreateBuilder<M>) -> laravel::Result<M> {
    connection::<M>()?
        .transaction(async |tx| {
            // The scope lives in the new row's columns, so the row goes in before its tree is
            // known. Roots of every tree take turns first, then the new root locks its own tree
            // and takes the bounds after the tree's last root.
            let mut locks = Locks::open::<M>(tx).await?;
            locks.roots::<M>(tx).await?;
            let node = with_depth(create.set(M::lft_column(), 0).set(M::rgt_column(), 0), 0).await?;
            let scope = node.scope();
            locks.tree(tx, &scope).await?;
            // The insert read its row back before the tree's lock: on MySQL that started the
            // transaction's snapshot, so the last bound needs a read of the latest rows.
            let last = last_bound(&locks, &scope, Some(node.node_key()), true).await?;
            // A plain query: placing the new root isn't an update of it, so no hooks or events.
            let values = Values::new()
                .set(M::lft_column().name(), last + 1)
                .set(M::rgt_column().name(), last + 2);
            __query::<M>()
                .filter(M::META.key.eq(node.node_key().clone()))
                .update_values(untouched::<M>(values))
                .await?;
            changed::<M>(TreeChange::Created, Some(node.node_key())).await?;
            let node = reload::<M>(node.node_key()).await?;
            locks.release_after_commit(tx).await?;
            Ok(node)
        })
        .await
}

/// Inserts a new root into the tree of `scope`, locking only that tree: one insert, with the
/// bounds after the tree's last root.
pub(crate) async fn create_root_in<M: NestedSet>(scope: Scope<M>, create: CreateBuilder<M>) -> laravel::Result<M> {
    connection::<M>()?
        .transaction(async |tx| {
            let mut locks = Locks::open::<M>(tx).await?;
            locks.tree(tx, &scope).await?;
            let last = last_bound(&locks, &scope, None, false).await?;
            let create = scope
                .fill(create)
                .set(M::lft_column(), last + 1)
                .set(M::rgt_column(), last + 2);
            let node = with_depth(create, 0).await?;
            if node.scope().lock_name() != scope.lock_name() {
                return Err(NestedSetError::OutsideScope { model: M::META.name }.into());
            }
            changed::<M>(TreeChange::Created, Some(node.node_key())).await?;
            locks.release_after_commit(tx).await?;
            Ok(node)
        })
        .await
}

/// The last bound of the tree of `scope`: its last root's right bound, `0` for an empty tree.
/// Reading only roots uses the parent index. `except` leaves out a root being placed.
async fn last_bound<M: NestedSet>(
    locks: &Locks,
    scope: &Scope<M>,
    except: Option<&M::Key>,
    latest: bool,
) -> laravel::Result<i64> {
    let mut roots = scope.apply(__query::<M>()).filter(M::where_root());
    if let Some(except) = except {
        roots = roots.filter(M::META.key.ne(except.clone()));
    }
    let roots = if latest {
        locks.latest(roots)
    } else {
        locks.fresh(roots)
    };
    // The last root itself rather than `max`: an aggregate drops `FOR UPDATE`, and with it the
    // read of the latest rows.
    let last = roots.order_by(M::rgt_column().desc()).first().await?;
    Ok(last.map_or(0, |root| root.rgt()))
}

/// Inserts a new node next to `anchor`, and reloads `anchor`.
pub(crate) async fn create_near<M: NestedSet>(
    anchor: &mut M,
    create: CreateBuilder<M>,
    place: NewPlace,
) -> laravel::Result<M>
where
    Option<M::Key>: IntoExpr,
{
    let scope = anchor.scope();
    let key = anchor.node_key().clone();
    let (node, fresh) = connection::<M>()?
        .transaction(async |tx| {
            let mut locks = Locks::open::<M>(tx).await?;
            locks.tree(tx, &scope).await?;
            // The caller's copy of the anchor may be stale: read its bounds again under the lock.
            let fresh = reload::<M>(&key).await?;
            let (position, parent) = match place {
                NewPlace::FirstChild => (fresh.lft() + 1, Some(key.clone())),
                NewPlace::LastChild => (fresh.rgt(), Some(key.clone())),
                NewPlace::Before => (fresh.lft(), fresh.parent_key().cloned()),
                NewPlace::After => (fresh.rgt() + 1, fresh.parent_key().cloned()),
            };
            let depth = stored_depth(&fresh) + i64::from(matches!(place, NewPlace::FirstChild | NewPlace::LastChild));
            shift::<M>(&locks, &scope, position, 2).await?;
            let create = scope
                .fill(create)
                .set(M::lft_column(), position)
                .set(M::rgt_column(), position + 1)
                .set(M::parent_column(), parent);
            let node = with_depth(create, depth).await?;
            changed::<M>(TreeChange::Created, Some(node.node_key())).await?;
            let fresh = reload::<M>(&key).await?;
            locks.release_after_commit(tx).await?;
            Ok((node, fresh))
        })
        .await?;
    *anchor = fresh;
    Ok(node)
}

/// Moves `node` with its subtree to `place` relative to `target` (ignored for `Place::Root`),
/// and reloads `node`.
pub(crate) async fn move_node<M: NestedSet>(node: &mut M, target: Option<&M>, place: Place) -> laravel::Result<()>
where
    Option<M::Key>: IntoExpr,
{
    let scope = node.scope();
    if let Some(target) = target
        && target.scope().lock_name() != scope.lock_name()
    {
        return Err(NestedSetError::ScopeMismatch {
            model: M::META.name,
            key: node.node_key().to_string(),
            target: target.node_key().to_string(),
        }
        .into());
    }
    let key = node.node_key().clone();
    let target_key = target.map(|target| target.node_key().clone());
    let fresh = connection::<M>()?
        .transaction_with_attempts(ATTEMPTS, async |tx| {
            let mut locks = Locks::open::<M>(tx).await?;
            if matches!(place, Place::Root) {
                locks.roots::<M>(tx).await?;
            }
            locks.tree(tx, &scope).await?;
            let fresh = reload::<M>(&key).await?;
            let (lft, rgt) = (fresh.lft(), fresh.rgt());

            let (position, parent, depth) = match &target_key {
                None => (last_bound(&locks, &scope, None, false).await? + 1, None, 0),
                Some(target_key) => {
                    let target = reload::<M>(target_key).await?;
                    if target.lft() >= lft && target.lft() <= rgt {
                        return Err(NestedSetError::MoveIntoOwnSubtree {
                            model: M::META.name,
                            key: key.to_string(),
                            target: target_key.to_string(),
                        }
                        .into());
                    }
                    let depth = stored_depth(&target);
                    match place {
                        Place::FirstChild => (target.lft() + 1, Some(target_key.clone()), depth + 1),
                        Place::LastChild => (target.rgt(), Some(target_key.clone()), depth + 1),
                        Place::Before => (target.lft(), target.parent_key().cloned(), depth),
                        Place::After | Place::Root => (target.rgt() + 1, target.parent_key().cloned(), depth),
                    }
                }
            };

            if position != lft && position != rgt + 1 {
                move_bounds::<M>(&locks, &scope, lft, rgt, position).await?;
            }
            if parent.as_ref() != fresh.parent_key() {
                let name = M::parent_column().name();
                __query::<M>()
                    .filter(M::META.key.eq(key.clone()))
                    .update_values(untouched::<M>(Values::new().set(name, parent)))
                    .await?;
            }
            changed::<M>(TreeChange::Moved, Some(&key)).await?;
            let moved = reload::<M>(&key).await?;
            let shift = depth - stored_depth(&fresh);
            if let Some(column) = M::depth_column()
                && shift != 0
            {
                let name = column.name();
                let subtree = M::lft_column().between(moved.lft(), moved.rgt());
                let values = untouched::<M>(Values::new().set(name, col(name) + shift));
                locks.update(&scope, subtree, values).await?;
            }
            let moved = reload::<M>(&key).await?;
            locks.release_after_commit(tx).await?;
            Ok(moved)
        })
        .await?;
    *node = fresh;
    Ok(())
}

/// Copies `node` with its subtree: as the last child of `target`, or as the last root of `node`'s
/// tree when `target` is `None`. Returns the copy of `node`.
pub(crate) async fn copy_subtree<M: NestedSet>(node: &M, target: Option<&M>) -> laravel::Result<M>
where
    Option<M::Key>: IntoExpr,
{
    let source_key = node.node_key().clone();
    let target_key = target.map(|target| target.node_key().clone());
    let source_scope = node.scope();
    let scope = target.map_or_else(|| node.scope(), NestedSet::scope);
    connection::<M>()?
        .transaction(async |tx| {
            let mut locks = Locks::open::<M>(tx).await?;
            if target_key.is_none() {
                locks.roots::<M>(tx).await?;
            }
            locks.tree(tx, &scope).await?;
            if source_scope.lock_name() != scope.lock_name() {
                locks.tree(tx, &source_scope).await?;
            }
            let source = reload::<M>(&source_key).await?;
            let rows = locks
                .fresh(__query::<M>().filter(M::where_descendant_or_self(&source)))
                .order_by(M::lft_column().asc())
                .get()
                .await?;

            let (position, top_parent, top_depth) = match &target_key {
                Some(target_key) => {
                    let target = reload::<M>(target_key).await?;
                    (target.rgt(), Some(target_key.clone()), stored_depth(&target) + 1)
                }
                None => (last_bound(&locks, &scope, None, false).await? + 1, None, 0),
            };
            shift::<M>(&locks, &scope, position, source.rgt() - source.lft() + 1).await?;

            // Rows come in tree order, so every parent is copied before its children.
            let offset = position - source.lft();
            let depth_offset = top_depth - stored_depth(&source);
            let mut copies: HashMap<M::Key, M::Key> = HashMap::new();
            let mut top = None;
            for row in &rows {
                let parent = if row.node_key() == source.node_key() {
                    top_parent.clone()
                } else {
                    row.parent_key().and_then(|parent| copies.get(parent)).cloned()
                };
                let create = scope
                    .fill(CreateBuilder::<M>::new().fill(Replica::__new(row)))
                    .set(M::lft_column(), row.lft() + offset)
                    .set(M::rgt_column(), row.rgt() + offset)
                    .set(M::parent_column(), parent);
                let copy = with_depth(create, stored_depth(row) + depth_offset).await?;
                copies.insert(row.node_key().clone(), copy.node_key().clone());
                top.get_or_insert(copy);
            }
            let top = top.expect("a subtree holds its own top");
            changed::<M>(TreeChange::Copied, Some(top.node_key())).await?;
            locks.release_after_commit(tx).await?;
            Ok(top)
        })
        .await
}

/// Deletes the node and its subtree, and closes the gap they leave. Returns the number of rows
/// deleted.
pub(crate) async fn delete_subtree<M: NestedSet>(node: &M) -> laravel::Result<u64> {
    let scope = node.scope();
    let key = node.node_key().clone();
    connection::<M>()?
        .transaction_with_attempts(ATTEMPTS, async |tx| {
            let mut locks = Locks::open::<M>(tx).await?;
            locks.tree(tx, &scope).await?;
            let fresh = reload::<M>(&key).await?;
            let (lft, rgt) = (fresh.lft(), fresh.rgt());
            let deleted = locks.delete(&scope, M::lft_column().between(lft, rgt)).await?;
            shift::<M>(&locks, &scope, rgt + 1, -(rgt - lft + 1)).await?;
            changed::<M>(TreeChange::Deleted, Some(&key)).await?;
            locks.release_after_commit(tx).await?;
            Ok(deleted)
        })
        .await
}

/// Moves the block `lft..=rgt` so that it starts at `position`, shifting the nodes between the
/// two places the other way: one `UPDATE`, whatever the size of the subtree.
async fn move_bounds<M: NestedSet>(
    locks: &Locks,
    scope: &Scope<M>,
    lft: i64,
    rgt: i64,
    position: i64,
) -> laravel::Result<()> {
    let width = rgt - lft + 1;
    // The other block that changes, and how far each of the two moves.
    let (from, to, node_shift, other_shift) = if position > rgt {
        (rgt + 1, position - 1, position - 1 - rgt, -width)
    } else {
        (position, lft - 1, position - lft, width)
    };
    let (low, high) = (from.min(lft), to.max(rgt));
    let driver = locks.driver();

    let mut values = Values::new();
    for name in [M::lft_column().name(), M::rgt_column().name()] {
        let column = quote(driver, name);
        // Only integers go into the SQL, so the expression can't carry anything else.
        let case = format!(
            "CASE WHEN {column} BETWEEN {lft} AND {rgt} THEN {column} + ({node_shift}) \
             WHEN {column} BETWEEN {from} AND {to} THEN {column} + ({other_shift}) \
             ELSE {column} END"
        );
        values = values.set(name, db::raw!(AssertSqlSafe(case)));
    }
    let rows = M::lft_column().between(low, high) | M::rgt_column().between(low, high);
    locks.update(scope, rows, untouched::<M>(values)).await
}

/// Adds `amount` to every bound at or after `position`: a positive amount opens a gap there, a
/// negative one closes it. One `UPDATE` over the rows whose right bound moves.
async fn shift<M: NestedSet>(locks: &Locks, scope: &Scope<M>, position: i64, amount: i64) -> laravel::Result<()> {
    let (lft, rgt) = (M::lft_column().name(), M::rgt_column().name());
    let quoted = quote(locks.driver(), lft);
    // Only integers go into the SQL, so the expression can't carry anything else.
    let case = format!("CASE WHEN {quoted} >= {position} THEN {quoted} + ({amount}) ELSE {quoted} END");
    let values = Values::new()
        .set(lft, db::raw!(AssertSqlSafe(case)))
        .set(rgt, col(rgt) + amount);
    locks
        .update(scope, M::rgt_column().ge(position), untouched::<M>(values))
        .await
}

/// The node's stored depth, `0` when the model has no depth column.
fn stored_depth<M: NestedSet>(node: &M) -> i64 {
    M::depth_column().map_or(0, |column| *column.get(node))
}

/// Sets the depth column of a create, when the model has one.
fn with_depth<M: NestedSet>(create: CreateBuilder<M>, depth: i64) -> CreateBuilder<M> {
    match M::depth_column() {
        Some(column) => create.set(column, depth),
        None => create,
    }
}

/// Keeps `updated_at` as it is: moving bounds doesn't change the rows' content.
pub(crate) fn untouched<M: Model>(values: Values) -> Values {
    match M::META.updated_at {
        Some(stamp) => values.set(stamp.name, col(stamp.name)),
        None => values,
    }
}

/// Quotes a column name for `driver`.
pub(crate) fn quote(driver: Driver, name: &str) -> String {
    match driver {
        Driver::MySql | Driver::MariaDb => format!("`{}`", name.replace('`', "``")),
        _ => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}
