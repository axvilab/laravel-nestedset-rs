//! The locks a write holds on its tree until its transaction ends.
//!
//! PostgreSQL takes transaction-scoped advisory locks and SQLite has one writer at a time. MySQL
//! and MariaDB have neither, and their row locks in REPEATABLE READ also lock the gaps of the
//! index next to a tree, so writers in neighbouring trees deadlock. There a write takes a named
//! lock per tree with `GET_LOCK`, on a session of the package's own small pool, and releases it
//! once the outermost transaction commits; its reads and writes then go by primary key, which
//! locks rows without gaps.

use laravel::db::{self, AnyTransaction, Builder, Condition, Driver, Values, col};
use laravel::model::__query;

use crate::node::NestedSet;
use crate::scope::Scope;

/// Rows per `UPDATE` or `DELETE` by primary key.
const BATCH: usize = 1_000;

/// The locks of one write.
pub(crate) struct Locks {
    driver: Driver,
    /// Whether the write runs inside a transaction of the caller's, whose snapshot may be older
    /// than the locks.
    nested: bool,
    #[cfg(feature = "mysql")]
    session: Option<mysql::Session>,
}

impl Locks {
    /// Starts the locks of a write in `tx`.
    #[cfg_attr(
        not(feature = "mysql"),
        allow(
            clippy::unused_async,
            clippy::unused_async_trait_impl,
            clippy::extra_unused_type_parameters
        )
    )]
    pub(crate) async fn open<M: NestedSet>(tx: &mut AnyTransaction<'_>) -> laravel::Result<Self> {
        let driver = tx.driver();
        Ok(Self {
            driver,
            nested: tx.level() > 1,
            #[cfg(feature = "mysql")]
            session: if is_mysql(driver) {
                Some(mysql::Session::open::<M>(tx).await?)
            } else {
                None
            },
        })
    }

    /// The database the write runs on.
    pub(crate) fn driver(&self) -> Driver {
        self.driver
    }

    /// Whether the rows go by primary key: on MySQL and MariaDB.
    fn by_key(&self) -> bool {
        is_mysql(self.driver)
    }

    /// Makes every other root creation and move to root in the table wait until this transaction
    /// ends.
    pub(crate) async fn roots<M: NestedSet>(&mut self, tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
        let name = format!("{}|roots", M::META.table);
        if self.named(&name).await? {
            return Ok(());
        }
        match self.driver {
            Driver::Postgres => advisory(tx, &name).await,
            Driver::MySql | Driver::MariaDb => {
                __query::<M>().filter(M::where_root()).lock_for_update().get().await?;
                Ok(())
            }
            Driver::Sqlite => take_write_lock::<M>().await,
        }
    }

    /// Makes every other write to the tree of `scope` wait until this transaction ends.
    pub(crate) async fn tree<M: NestedSet>(
        &mut self,
        tx: &mut AnyTransaction<'_>,
        scope: &Scope<M>,
    ) -> laravel::Result<()> {
        let name = scope.lock_name();
        if self.named(&name).await? {
            return Ok(());
        }
        match self.driver {
            Driver::Postgres => advisory(tx, &name).await,
            Driver::MySql | Driver::MariaDb => {
                // Without the `mysql` feature: the roots' rows, and the gaps next to them.
                scope
                    .apply(__query::<M>())
                    .filter(M::where_root())
                    .lock_for_update()
                    .get()
                    .await?;
                Ok(())
            }
            Driver::Sqlite => take_write_lock::<M>().await,
        }
    }

    /// Takes the named lock `name` when this write uses named locks.
    #[cfg_attr(not(feature = "mysql"), allow(clippy::unused_async, clippy::unused_async_trait_impl))]
    async fn named(&mut self, name: &str) -> laravel::Result<bool> {
        #[cfg(feature = "mysql")]
        if let Some(session) = &mut self.session {
            session.lock(name).await?;
            return Ok(true);
        }
        let _ = name;
        Ok(false)
    }

    /// Releases the named locks once the outermost transaction commits. When it rolls back
    /// instead, the session closes, and the server releases them.
    #[cfg_attr(not(feature = "mysql"), allow(clippy::unused_async, clippy::unused_async_trait_impl))]
    pub(crate) async fn release_after_commit(self, tx: &AnyTransaction<'_>) -> laravel::Result<()> {
        #[cfg(feature = "mysql")]
        if let Some(session) = self.session {
            tx.after_commit(move || session.release()).await?;
        }
        let _ = tx;
        Ok(())
    }

    /// `query`, reading the latest committed rows: inside a caller's transaction on MySQL, a
    /// plain read could see a snapshot from before the locks.
    pub(crate) fn fresh<M: NestedSet>(&self, query: Builder<M>) -> Builder<M> {
        if self.by_key() && self.nested {
            query.lock_for_update()
        } else {
            query
        }
    }

    /// `query`, reading the latest committed rows on MySQL even outside a caller's transaction:
    /// for a read that follows other reads of the same transaction made before the locks.
    pub(crate) fn latest<M: NestedSet>(&self, query: Builder<M>) -> Builder<M> {
        if self.by_key() { query.lock_for_update() } else { query }
    }

    /// Updates the rows of `scope` that `condition` matches. On MySQL it finds their keys first
    /// and updates by key, so the update locks just those rows.
    pub(crate) async fn update<M: NestedSet>(
        &self,
        scope: &Scope<M>,
        condition: Condition,
        values: Values,
    ) -> laravel::Result<()> {
        if !self.by_key() {
            scope
                .apply(__query::<M>())
                .filter(condition)
                .update_values(values)
                .await?;
            return Ok(());
        }
        for chunk in self.keys(scope, condition).await?.chunks(BATCH) {
            __query::<M>()
                .filter(M::META.key.is_in(chunk.to_vec()))
                .update_values(values.clone())
                .await?;
        }
        Ok(())
    }

    /// Deletes the rows of `scope` that `condition` matches, by key on MySQL. Returns how many.
    pub(crate) async fn delete<M: NestedSet>(&self, scope: &Scope<M>, condition: Condition) -> laravel::Result<u64> {
        if !self.by_key() {
            return scope.apply(__query::<M>()).filter(condition).delete().await;
        }
        let mut deleted = 0;
        for chunk in self.keys(scope, condition).await?.chunks(BATCH) {
            deleted += __query::<M>()
                .filter(M::META.key.is_in(chunk.to_vec()))
                .delete()
                .await?;
        }
        Ok(deleted)
    }

    async fn keys<M: NestedSet>(&self, scope: &Scope<M>, condition: Condition) -> laravel::Result<Vec<M::Key>> {
        self.fresh(scope.apply(__query::<M>()).filter(condition))
            .pluck(M::META.key)
            .await
    }
}

fn is_mysql(driver: Driver) -> bool {
    matches!(driver, Driver::MySql | Driver::MariaDb)
}

async fn advisory(tx: &mut AnyTransaction<'_>, name: &str) -> laravel::Result<()> {
    db::query!(tx, "SELECT pg_advisory_xact_lock(hashtext({name}))")
        .select()
        .await?;
    Ok(())
}

/// SQLite has one writer at a time: take the write lock now, before reading any bound.
async fn take_write_lock<M: NestedSet>() -> laravel::Result<()> {
    let name = M::lft_column().name();
    __query::<M>()
        .filter(db::raw!("1 = 0"))
        .update_values(Values::new().set(name, col(name)))
        .await?;
    Ok(())
}

#[cfg(feature = "mysql")]
mod mysql {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
    use std::time::{Duration, Instant};

    use laravel::config::database::{ConnectionConfig, Database, Source};
    use laravel::db::sqlx::pool::PoolConnection;
    use laravel::db::sqlx::{self, MySql};
    use laravel::db::{self, AnyConnection, AnyTransaction, DatabaseManager};

    use crate::node::NestedSet;
    use crate::ops::connection;

    /// Connections the package's pools hold at most: a write waits here for a session, not on
    /// the application's pool, so writers waiting for a lock never starve the transactions that
    /// hold it.
    const SESSIONS: u32 = 16;

    /// How long a write waits between two tries of a lock that another session holds.
    const RETRY: Duration = Duration::from_millis(20);

    /// A session holding named locks for the writes on one transaction connection. `GET_LOCK` is
    /// re-entrant on a session, so two writes in one transaction share the locks instead of
    /// waiting for each other until the commit that would release them.
    struct Shared {
        connection: tokio::sync::Mutex<Option<PoolConnection<MySql>>>,
        /// How long `InnoDB` waits for a row lock: a lock wait gives up after as long.
        timeout: Duration,
    }

    /// The writes using each shared session, by the transaction connection's id.
    type Registry = HashMap<i64, (Arc<Shared>, usize)>;

    fn registry() -> MutexGuard<'static, Registry> {
        static REGISTRY: OnceLock<Mutex<Registry>> = OnceLock::new();
        REGISTRY
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// One write's use of a shared session, with the locks it took. It releases exactly those,
    /// so another write sharing the session keeps its own, even a write of the next transaction
    /// on the same connection that starts before this one's release has run.
    pub(super) struct Session {
        key: i64,
        shared: Arc<Shared>,
        held: Vec<String>,
        released: bool,
    }

    impl Session {
        pub(super) async fn open<M: NestedSet>(tx: &mut AnyTransaction<'_>) -> laravel::Result<Self> {
            let key: i64 = db::query!(tx, "SELECT CAST(CONNECTION_ID() AS SIGNED)")
                .scalar()
                .await?
                .unwrap_or_default();
            if let Some(shared) = join(key) {
                return Ok(Self::new(key, shared));
            }
            let pool = pool(&connection::<M>()?)?;
            let mut session = pool.typed::<MySql>()?.acquire().await?;
            let seconds: i64 = sqlx::query_scalar("SELECT CAST(@@innodb_lock_wait_timeout AS SIGNED)")
                .fetch_one(&mut *session)
                .await?;
            let fresh = Arc::new(Shared {
                connection: tokio::sync::Mutex::new(Some(session)),
                timeout: Duration::from_secs(u64::try_from(seconds).unwrap_or(50)),
            });
            let mut registry = registry();
            // Another write on this connection may have got there first: then share its session,
            // and this one goes back to the pool unused.
            let shared = if let Some((shared, users)) = registry.get_mut(&key) {
                *users += 1;
                Arc::clone(shared)
            } else {
                registry.insert(key, (Arc::clone(&fresh), 1));
                fresh
            };
            drop(registry);
            Ok(Self::new(key, shared))
        }

        fn new(key: i64, shared: Arc<Shared>) -> Self {
            Self {
                key,
                shared,
                held: Vec::new(),
                released: false,
            }
        }

        /// Takes the lock `name`, trying again while another session holds it, as long as
        /// `InnoDB` waits for a row lock. The shared session is free between the tries, so a
        /// write waiting here never blocks a release on the same session.
        pub(super) async fn lock(&mut self, name: &str) -> laravel::Result<()> {
            let deadline = Instant::now() + self.shared.timeout;
            loop {
                let locked: Option<i64> = {
                    let mut connection = self.shared.connection.lock().await;
                    let Some(connection) = connection.as_mut() else {
                        return Err(laravel::Error::msg("The nested set lock session closed."));
                    };
                    sqlx::query_scalar("SELECT GET_LOCK(CONCAT('nestedset:', SHA1(?)), 0)")
                        .bind(name)
                        .fetch_one(&mut **connection)
                        .await?
                };
                if locked == Some(1) {
                    self.held.push(name.to_owned());
                    return Ok(());
                }
                if Instant::now() >= deadline {
                    return Err(laravel::Error::msg(format!(
                        "Timed out waiting for the nested set lock on `{name}`."
                    )));
                }
                tokio::time::sleep(RETRY).await;
            }
        }

        /// Releases this write's locks, after the outermost transaction commits.
        pub(super) async fn release(mut self) -> laravel::Result<()> {
            self.released = true;
            leave(self.key, Arc::clone(&self.shared), std::mem::take(&mut self.held)).await;
            Ok(())
        }
    }

    impl Drop for Session {
        /// A write that ends without its release, after an error or a rollback, releases its
        /// locks in the background.
        fn drop(&mut self) {
            if self.released {
                return;
            }
            let (key, shared, held) = (self.key, Arc::clone(&self.shared), std::mem::take(&mut self.held));
            match tokio::runtime::Handle::try_current() {
                Ok(runtime) => drop(runtime.spawn(leave(key, shared, held))),
                // Without a runtime, close the session: the server drops every lock it holds.
                Err(_) => {
                    if let Ok(mut connection) = shared.connection.try_lock()
                        && let Some(connection) = connection.take()
                    {
                        drop(connection.detach());
                    }
                }
            }
        }
    }

    /// The shared session of the transaction connection `key`, counting one more write on it.
    fn join(key: i64) -> Option<Arc<Shared>> {
        let mut registry = registry();
        let (shared, users) = registry.get_mut(&key)?;
        *users += 1;
        Some(Arc::clone(shared))
    }

    /// Releases `held` on `shared`, and counts one write fewer on it. The last write releases
    /// anything left and lets the session go back to its pool.
    async fn leave(key: i64, shared: Arc<Shared>, held: Vec<String>) {
        {
            let mut connection = shared.connection.lock().await;
            for name in &held {
                let Some(session) = connection.as_mut() else {
                    break;
                };
                let released = sqlx::query("SELECT RELEASE_LOCK(CONCAT('nestedset:', SHA1(?)))")
                    .bind(name)
                    .execute(&mut **session)
                    .await;
                if released.is_err() {
                    // A session that can't release closes, which releases its locks.
                    if let Some(session) = connection.take() {
                        drop(session.detach());
                    }
                }
            }
        }
        let last = {
            let mut registry = registry();
            match registry.get_mut(&key) {
                Some((current, users)) if Arc::ptr_eq(current, &shared) => {
                    *users -= 1;
                    let last = *users == 0;
                    if last {
                        registry.remove(&key);
                    }
                    last
                }
                _ => false,
            }
        };
        if last {
            let mut connection = shared.connection.lock().await;
            if let Some(session) = connection.as_mut()
                && sqlx::query("SELECT RELEASE_ALL_LOCKS()")
                    .execute(&mut **session)
                    .await
                    .is_err()
                && let Some(session) = connection.take()
            {
                drop(session.detach());
            }
        }
    }

    /// The package's pool for the database `connection` points at.
    fn pool(connection: &AnyConnection) -> laravel::Result<AnyConnection> {
        static POOLS: OnceLock<Mutex<HashMap<String, AnyConnection>>> = OnceLock::new();
        let configuration = connection.configuration();
        let key = match &configuration.source {
            Source::Url(url) => url.clone(),
            _ => connection.name().to_owned(),
        };
        let pools = POOLS.get_or_init(|| Mutex::new(HashMap::new()));
        let mut pools = pools.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pool) = pools.get(&key) {
            return Ok(pool.clone());
        }
        let mut config: ConnectionConfig = configuration.clone();
        config.max_connections = SESSIONS;
        config.init_sql.clear();
        let pool = DatabaseManager::new(&Database::default(), std::env::temp_dir()).connect(config)?;
        pools.insert(key, pool.clone());
        Ok(pool)
    }
}
