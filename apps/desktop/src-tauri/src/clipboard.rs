//! Write the original line endings. WebView2 normalizes every LF in plain text to CRLF.
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND},
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
    },
};

const CF_UNICODETEXT: u32 = 13;

#[tauri::command]
pub(crate) async fn copy_text(window: tauri::WebviewWindow, text: String) -> Result<(), String> {
    if text.contains('\0') {
        return Err("Cannot copy text containing a null character.".into());
    }
    let words: Vec<u16> = text.encode_utf16().chain([0]).collect();
    for attempt in 0..5 {
        if attempt != 0 {
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        // Open and close on the same thread. Only contention is retried.
        if let Some(result) = publish(window.hwnd().map_err(|e| e.to_string())?.0, &words) {
            return result.map_err(String::from);
        }
    }
    Err("The clipboard is busy.".into())
}

fn publish(owner: HWND, words: &[u16]) -> Option<Result<(), &'static str>> {
    // SAFETY: the live window owns the clipboard. The allocation includes the terminator
    // and remains ours until SetClipboardData succeeds. No pointer survives unlocking.
    unsafe {
        if OpenClipboard(owner) == 0 {
            return None;
        }
        let memory = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of_val(words));
        let mut result = Err("Cannot copy text to the clipboard.");
        if !memory.is_null() {
            let dest = GlobalLock(memory).cast::<u16>();
            if !dest.is_null() {
                std::ptr::copy_nonoverlapping(words.as_ptr(), dest, words.len());
                GlobalUnlock(memory);
                if EmptyClipboard() != 0 && !SetClipboardData(CF_UNICODETEXT, memory).is_null() {
                    result = Ok(());
                }
            }
            if result.is_err() {
                GlobalFree(memory);
            }
        }
        CloseClipboard();
        Some(result)
    }
}
