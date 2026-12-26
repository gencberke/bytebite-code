//! The one way the app creates a process on Windows for its own work
//! (platform seam 6): providers, their probes and sign-ins, and Git commands.
//! Callers keep their own policy (what may run, its environment, its
//! transport, when it may start); this crate only creates the process, and
//! every process it creates:
//!
//! - inherits no handles for a pseudoconsole, or exactly the three standard
//!   handles it is given, listed with
//!   `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`, never another handle the app holds;
//! - is a member of the given Job Object from its creation
//!   (`PROC_THREAD_ATTRIBUTE_JOB_LIST`), never assigned to it afterwards, so a
//!   crash between creation and assignment cannot leave it unowned;
//! - is created suspended, and only its own primary thread, the handle
//!   `CreateProcessW` returned, is resumed;
//! - has no console window, and is a native `.exe` named by its full path, so
//!   it is never run through `cmd.exe`.
//!
//! Both attributes need Windows 10 or Windows Server 2016. On an older
//! Windows the job list is refused when the start is prepared and nothing is
//! created: the start fails with that error.
//!
//! A listed handle must be inheritable while the process is created. The
//! crate marks it so only for the duration of the call, under one lock for
//! the whole app, and clears it again. A start that inherits every
//! inheritable handle (as the standard library's `Command` does on Windows)
//! would still see a handle in that moment, which is why nothing else in the
//! app may start a process with inheritance.
//!
//! Elsewhere the crate is empty.
#![cfg(windows)]

mod command_line;
mod environment;
mod job;
mod start;
mod stdio;

pub use command_line::{COMMAND_LINE_LIMIT, CommandLineError, command_line};
pub use environment::{Environment, variable_key};
pub use job::{active_processes, allow_finish_on_close, create_job, terminate_job};
pub use start::{PrimaryThread, PseudoConsole, Start, Suspended, exit_code, start_suspended, wait};
pub use stdio::{null_device, pipe};
