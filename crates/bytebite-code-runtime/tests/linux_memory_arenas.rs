//! One test in its own process: the limit is process-wide and must be set
//! before a second thread starts, so the harness is left out.

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() {
    // glibc reads an inherited limit before main, which would hide a missing one.
    if std::env::var_os("MALLOC_ARENA_MAX").is_some() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .env_remove("MALLOC_ARENA_MAX")
            .status()
            .unwrap();
        std::process::exit(status.code().unwrap_or(1));
    }
    linux::the_limit_holds_here_and_stays_out_of_launches();
}

#[cfg(target_os = "linux")]
mod linux {
    use bytebite_code_runtime::{Job, limit_memory_arenas};
    use std::{path::Path, sync::Barrier, time::Duration};
    use tokio::io::{AsyncBufReadExt, BufReader};

    /// The arenas glibc reports for this process.
    fn arenas() -> usize {
        let mut text = std::ptr::null_mut();
        let mut length = 0;
        // SAFETY: open_memstream owns the buffer until fclose; then it is ours to free.
        unsafe {
            let stream = libc::open_memstream(&mut text, &mut length);
            assert_eq!(libc::malloc_info(0, stream), 0);
            libc::fclose(stream);
            let report = std::slice::from_raw_parts(text.cast::<u8>(), length);
            let count = String::from_utf8_lossy(report).matches("<heap nr=").count();
            libc::free(text.cast());
            count
        }
    }

    pub fn the_limit_holds_here_and_stays_out_of_launches() {
        // SAFETY: no other thread exists yet.
        unsafe { limit_memory_arenas() };

        // Threads allocating at the same time would otherwise each get an arena.
        let together = Barrier::new(16);
        std::thread::scope(|scope| {
            for _ in 0..16 {
                scope.spawn(|| {
                    let held = vec![1_u8; 4096];
                    together.wait();
                    std::hint::black_box(&held);
                });
            }
        });
        let count = arenas();
        assert!(count <= 2, "{count} arenas");

        // WebKit's processes inherit the limit; an agent's do not.
        assert_eq!(std::env::var("MALLOC_ARENA_MAX").as_deref(), Ok("2"));
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let found = runtime.block_on(async {
            let directory = tempfile::tempdir().unwrap();
            let (mut job, _input, output) = Job::spawn(
                Path::new(env!("CARGO_BIN_EXE_bytebite-code-owned-process-fixture")),
                directory.path(),
                &["env", "MALLOC_ARENA_MAX"],
                None,
                None,
            )
            .await
            .unwrap();
            let mut lines = BufReader::new(output).lines();
            let line = tokio::time::timeout(Duration::from_secs(5), lines.next_line());
            let line = line.await.unwrap().unwrap().unwrap();
            job.cleanup().unwrap();
            line
        });
        assert_eq!(found, "[]");
    }
}
