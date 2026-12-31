//! Names as Git on macOS reads them from a folder.
//!
//! With `core.precomposeunicode`, which `git init` sets there, Git composes
//! each name it lists before matching ignore rules. It takes the paths given
//! to `git check-ignore --stdin` as they are, so they are composed here, with
//! the system converter Git uses: other normalizations differ from it.
use super::Candidate;
use crate::{CheckpointError, GitRepository, Result, git_process};
use std::{
    ffi::{CStr, c_char, c_int, c_void},
    io, ptr,
};

#[link(name = "iconv")]
unsafe extern "C" {
    fn iconv_open(to: *const c_char, from: *const c_char) -> *mut c_void;
    fn iconv(
        converter: *mut c_void,
        input: *mut *mut c_char,
        input_left: *mut usize,
        output: *mut *mut c_char,
        output_left: *mut usize,
    ) -> usize;
    fn iconv_close(converter: *mut c_void) -> c_int;
}

struct Converter(*mut c_void);

impl Converter {
    fn open() -> Result<Self> {
        const COMPOSED: &CStr = c"UTF-8";
        const ON_DISK: &CStr = c"UTF-8-MAC";
        // SAFETY: both names are valid C strings.
        let converter = unsafe { iconv_open(COMPOSED.as_ptr(), ON_DISK.as_ptr()) };
        if converter as isize == -1 {
            return Err(CheckpointError::Io {
                operation: "open the file name converter".into(),
                source: io::Error::last_os_error(),
            });
        }
        Ok(Self(converter))
    }

    /// The composed name, or none where Git keeps the name on disk because
    /// the converter does not take it.
    fn compose(&self, name: &[u8]) -> Option<Vec<u8>> {
        // A few characters are only written decomposed, in more bytes.
        let mut composed = vec![0u8; name.len() * 4 + 16];
        let mut input = name.as_ptr().cast_mut().cast::<c_char>();
        let mut input_left = name.len();
        let mut output = composed.as_mut_ptr().cast::<c_char>();
        let mut output_left = composed.len();
        // SAFETY: the pointers and lengths describe the two live buffers, and
        // iconv does not write to its input. The first call resets the
        // converter, the last one writes a character it still holds back.
        let converted = unsafe {
            iconv(
                self.0,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            );
            iconv(
                self.0,
                &mut input,
                &mut input_left,
                &mut output,
                &mut output_left,
            ) != usize::MAX
                && input_left == 0
                && iconv(
                    self.0,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    &mut output,
                    &mut output_left,
                ) != usize::MAX
        };
        composed.truncate(composed.len() - output_left);
        converted.then_some(composed)
    }
}

impl Drop for Converter {
    fn drop(&mut self) {
        // SAFETY: the converter was opened by `open` and is closed once.
        unsafe { iconv_close(self.0) };
    }
}

/// Composes paths name by name. The converter is opened by the first path that
/// is not ASCII, which most workspaces never have.
#[derive(Default)]
pub(crate) struct Composer(Option<Converter>);

impl Composer {
    /// `path` as Git would match it, where that differs from the name on disk.
    pub(crate) fn path(&mut self, path: &[u8]) -> Result<Option<Vec<u8>>> {
        if path.is_ascii() {
            return Ok(None);
        }
        let converter = match &self.0 {
            Some(converter) => converter,
            None => self.0.insert(Converter::open()?),
        };
        let composed = path
            .split(|byte| *byte == b'/')
            .map(|name| {
                (!name.is_ascii())
                    .then(|| converter.compose(name))
                    .flatten()
                    .unwrap_or_else(|| name.to_vec())
            })
            .collect::<Vec<_>>()
            .join(&b'/');
        Ok((composed != path).then_some(composed))
    }
}

/// Ask about each candidate under the name Git would match. Git's setting is
/// read only when a name differs, which most workspaces never have.
pub(super) fn compose(repository: &GitRepository, candidates: &mut [Candidate]) -> Result<()> {
    let mut composer = Composer::default();
    let mut composed = Vec::new();
    for (position, candidate) in candidates.iter().enumerate() {
        if candidate.tracked {
            continue;
        }
        if let Some(query) = composer.path(&candidate.query)? {
            composed.push((position, query));
        }
    }
    if !composed.is_empty() && enabled(repository)? {
        for (position, query) in composed {
            candidates[position].query = query;
        }
    }
    Ok(())
}

fn enabled(repository: &GitRepository) -> Result<bool> {
    let output = git_process::output(
        repository,
        git_process::Location::Worktree,
        None,
        &["config", "--type=bool", "--get", "core.precomposeunicode"],
    )?;
    if output.status.code() == Some(1) {
        return Ok(false);
    }
    let value = git_process::check("config core.precomposeunicode".into(), output)?;
    Ok(value.trim_ascii() == b"true")
}
