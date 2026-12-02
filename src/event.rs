//! `TreeChanged`: the event every write to a tree dispatches.

use laravel::event::Event;
use laravel::model::Model;

/// What a write did to a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TreeChange {
    /// A node was created.
    Created,
    /// A node moved with its subtree.
    Moved,
    /// A node was copied with its subtree; the key is the copy's.
    Copied,
    /// A node was deleted with its subtree.
    Deleted,
    /// The tree was rearranged from a list.
    Arranged,
    /// `fix_tree` changed rows.
    Fixed,
}

/// Dispatched after a write to a tree commits, so a listener can drop a cached menu or category
/// list:
///
/// ```no_run
/// # use laravel::model::{Column, model};
/// # use laravel_nestedset::NestedSet;
/// # #[model]
/// # pub struct Category {
/// #     pub id: i64,
/// #     #[default]
/// #     pub lft: i64,
/// #     #[default]
/// #     pub rgt: i64,
/// #     pub parent_id: Option<i64>,
/// # }
/// # impl NestedSet for Category {
/// #     fn lft_column() -> Column<Self, i64> { Category::lft }
/// #     fn rgt_column() -> Column<Self, i64> { Category::rgt }
/// #     fn parent_column() -> Column<Self, Option<i64>> { Category::parent_id }
/// # }
/// use laravel::event::{Event, listener};
/// use laravel_nestedset::TreeChanged;
///
/// #[listener]
/// async fn forget_the_menu(event: Event<TreeChanged>) {
///     if event.is_for::<Category>() {
///         // Drop the cached category menu...
///     }
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Event)]
pub struct TreeChanged {
    /// The model's name, `M::META.name`.
    pub model: String,
    /// What happened.
    pub change: TreeChange,
    /// The key of the node that was created, moved, or deleted, as text. `None` for
    /// [`TreeChange::Arranged`] and [`TreeChange::Fixed`], which touch many nodes.
    pub key: Option<String>,
}

impl TreeChanged {
    pub(crate) fn new<M: Model>(change: TreeChange, key: Option<&M::Key>) -> Self {
        Self {
            model: M::META.name.to_owned(),
            change,
            key: key.map(ToString::to_string),
        }
    }

    /// Whether the event is about the model `M`.
    #[must_use]
    pub fn is_for<M: Model>(&self) -> bool {
        self.model == M::META.name
    }
}

/// Dispatches the event. Inside a transaction, listeners run once it commits.
pub(crate) async fn changed<M: Model>(change: TreeChange, key: Option<&M::Key>) -> laravel::Result<()> {
    laravel::event::dispatch(TreeChanged::new::<M>(change, key)).await
}
