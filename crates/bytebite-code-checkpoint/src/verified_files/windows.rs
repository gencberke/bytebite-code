//! On Windows every capture still reads every file: a folder's listing can
//! report outdated metadata, so reuse needs a handle per file first. Even
//! then a file's times are certain only once every handle that wrote it is
//! closed, so an unchanged stamp does not prove unchanged bytes.
use crate::{GitRepository, working_file::Stamp};
use std::path::Path;

pub(crate) struct VerifiedFiles;

impl VerifiedFiles {
    pub(crate) fn open(_store: &Path, _repository: &GitRepository) -> Self {
        Self
    }

    pub(crate) fn holds(&mut self, _path: &[u8], _oid: &str, _stamp: &Stamp) -> bool {
        false
    }

    pub(crate) fn add(&mut self, _path: &[u8], _oid: &str, _stamp: &Stamp) {}

    pub(crate) fn save(self, _complete: bool) {}
}

pub(crate) fn sweep(_store: &Path) {}
