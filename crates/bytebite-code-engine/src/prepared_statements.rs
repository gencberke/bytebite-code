//! Every commit runs the same few dozen statements under the engine lock, so
//! they stay prepared. SQL built for one call uses `Connection` directly.
use rusqlite::{Connection, Params, Row, config::DbConfig};

/// More than the distinct statements of the commit and read paths: past the
/// limit, least-recently-used eviction would prepare each of them again.
const CAPACITY: usize = 192;

/// Keep statements prepared on `connection`. SQLite would otherwise plan one
/// again after each binding wherever a value could select a partial index.
/// Queries that rely on a partial index spell its condition out.
pub(super) fn keep(connection: &Connection) -> rusqlite::Result<()> {
    connection.set_prepared_statement_cache_capacity(CAPACITY);
    connection
        .set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_QPSG, true)
        .map(|_| ())
}

pub(super) trait PreparedStatements {
    fn execute_prepared(&self, sql: &'static str, params: impl Params) -> rusqlite::Result<usize>;
    fn query_row_prepared<T>(
        &self,
        sql: &'static str,
        params: impl Params,
        read: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T>;
}

impl PreparedStatements for Connection {
    fn execute_prepared(&self, sql: &'static str, params: impl Params) -> rusqlite::Result<usize> {
        self.prepare_cached(sql)?.execute(params)
    }

    fn query_row_prepared<T>(
        &self,
        sql: &'static str,
        params: impl Params,
        read: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        self.prepare_cached(sql)?.query_row(params, read)
    }
}
