//! What the engine's own connection did: statements run, SQL compiled,
//! commits and written pages. Tests compare it instead of elapsed time.
use super::Engine;
use rusqlite::ffi;
use std::ffi::{c_char, c_int, c_uint, c_void};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Work {
    pub statements: usize,
    /// Virtual-machine steps, which grow with the rows a statement visits.
    pub steps: i32,
    /// Authorizer calls while planning SQL. A commit whose statements are all
    /// prepared makes two, for BEGIN and COMMIT.
    pub compiled: usize,
    pub commits: usize,
    pub pages: i32,
}

/// Counts for as long as it lives. The engine lock serializes the callbacks.
pub(super) struct CommitMeter<'a> {
    engine: &'a Engine,
    work: Box<std::cell::UnsafeCell<Work>>,
}

unsafe extern "C" fn statement(
    kind: c_uint,
    work: *mut c_void,
    statement: *mut c_void,
    sql: *mut c_void,
) -> c_int {
    // SAFETY: the meter outlives its registration. SQLite passes the finished
    // statement for SQLITE_TRACE_PROFILE, and with it the unexpanded text for
    // SQLITE_TRACE_STMT.
    unsafe {
        let work = &mut *work.cast::<Work>();
        if kind == ffi::SQLITE_TRACE_PROFILE {
            work.steps +=
                ffi::sqlite3_stmt_status(statement.cast(), ffi::SQLITE_STMTSTATUS_VM_STEP, 1);
            return 0;
        }
        work.statements += 1;
        let sql = std::ffi::CStr::from_ptr(sql.cast::<c_char>());
        work.commits += usize::from(sql.to_bytes().eq_ignore_ascii_case(b"COMMIT"));
    }
    0
}

unsafe extern "C" fn compile(
    work: *mut c_void,
    _: c_int,
    _: *const c_char,
    _: *const c_char,
    _: *const c_char,
    _: *const c_char,
) -> c_int {
    // SAFETY: as above.
    unsafe { (*work.cast::<Work>()).compiled += 1 };
    ffi::SQLITE_OK
}

impl<'a> CommitMeter<'a> {
    pub fn start(engine: &'a Engine) -> Self {
        let meter = Self {
            engine,
            work: Box::default(),
        };
        meter.handle(|db| {
            let work = meter.work.get().cast::<c_void>();
            // SAFETY: the connection is held by the engine lock, and Drop
            // removes both callbacks before the counts go.
            unsafe {
                ffi::sqlite3_trace_v2(
                    db,
                    ffi::SQLITE_TRACE_STMT | ffi::SQLITE_TRACE_PROFILE,
                    Some(statement),
                    work,
                );
                ffi::sqlite3_set_authorizer(db, Some(compile), work);
            }
        });
        meter.take();
        meter
    }

    fn handle<T>(&self, run: impl FnOnce(*mut ffi::sqlite3) -> T) -> T {
        let state = self.engine.0.state.lock().unwrap();
        // SAFETY: the guard outlives the borrowed handle.
        run(unsafe { state.store.as_ref().unwrap().connection.handle() })
    }

    pub fn take(&self) -> Work {
        self.handle(|db| {
            let (mut pages, mut high) = (0, 0);
            // SAFETY: the engine lock held by `handle` excludes the callbacks.
            unsafe {
                ffi::sqlite3_db_status(
                    db,
                    ffi::SQLITE_DBSTATUS_CACHE_WRITE,
                    &raw mut pages,
                    &raw mut high,
                    1,
                );
                let mut work = std::mem::take(&mut *self.work.get());
                work.pages = pages;
                work
            }
        })
    }
}

impl Drop for CommitMeter<'_> {
    fn drop(&mut self) {
        self.handle(|db| {
            // SAFETY: as in `start`.
            unsafe {
                ffi::sqlite3_trace_v2(db, 0, None, std::ptr::null_mut());
                ffi::sqlite3_set_authorizer(db, None, std::ptr::null_mut());
            }
        });
    }
}
