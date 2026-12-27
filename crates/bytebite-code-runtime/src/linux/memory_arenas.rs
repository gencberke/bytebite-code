//! glibc opens another memory arena for nearly every busy thread and seldom
//! returns what one has held. The host and its WebKit processes run dozens of
//! threads, so what they have freed stays resident.
use std::sync::atomic::{AtomicBool, Ordering};

const VARIABLE: &str = "MALLOC_ARENA_MAX";
const ARENAS: u8 = 2;
static SET_HERE: AtomicBool = AtomicBool::new(false);

/// Caps the arenas of this process and, through its environment, of the
/// WebKit processes it starts. A limit the user launched the app with stays.
///
/// # Safety
/// Call before the process has a second thread: it changes the environment.
pub unsafe fn limit_memory_arenas() {
    if std::env::var_os(VARIABLE).is_some() {
        return;
    }
    // SAFETY: the caller runs this before any other thread can read the
    // environment. mallopt only stores the limit.
    unsafe {
        std::env::set_var(VARIABLE, ARENAS.to_string());
        libc::mallopt(libc::M_ARENA_MAX, ARENAS.into());
    }
    SET_HERE.store(true, Ordering::Relaxed);
}

/// The variable above when the app set it, for launches to leave out: agents,
/// terminals, editors and browsers choose their own allocator limits.
pub fn app_only_variable() -> Option<&'static str> {
    SET_HERE.load(Ordering::Relaxed).then_some(VARIABLE)
}
