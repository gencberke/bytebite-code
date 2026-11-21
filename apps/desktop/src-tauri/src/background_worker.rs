/// Runs blocking command work off the async runtime. A worker that panics or
/// is cancelled returns the command's fixed `failure` text, so panic and
/// cancellation messages never reach the renderer.
pub(crate) async fn run<T: Send + 'static>(
    failure: &'static str,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| failure.to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_failed_worker_returns_the_fixed_text() {
        let result: Result<(), String> =
            tauri::async_runtime::block_on(super::run("Settings reader failed", || {
                panic!("private panic detail")
            }));
        assert_eq!(result, Err("Settings reader failed".to_owned()));
    }

    #[test]
    fn a_finished_worker_returns_its_value() {
        let result = tauri::async_runtime::block_on(super::run("unused", || 7));
        assert_eq!(result, Ok(7));
    }
}
