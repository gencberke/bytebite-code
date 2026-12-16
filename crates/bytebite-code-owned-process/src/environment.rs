//! A child's environment block, built in full by the caller: nothing reaches
//! the child that the caller did not keep or set.
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    io,
    os::windows::ffi::OsStrExt,
};

/// Variables by name as Windows compares names: without case. Setting a name
/// replaces a variable of the same name in any case.
#[derive(Clone, Debug, Default)]
pub struct Environment(BTreeMap<Vec<u16>, (OsString, OsString)>);

impl Environment {
    /// The app's own environment.
    pub fn inherited() -> Self {
        let mut environment = Self::default();
        for (name, value) in std::env::vars_os() {
            environment.set(name, value);
        }
        environment
    }

    pub fn set(&mut self, name: impl Into<OsString>, value: impl Into<OsString>) {
        let name = name.into();
        self.0.insert(variable_key(&name), (name, value.into()));
    }

    pub fn remove(&mut self, name: &OsStr) {
        self.0.remove(&variable_key(name));
    }

    /// Keep only the variables whose name `keep` accepts.
    pub fn retain(&mut self, mut keep: impl FnMut(&OsStr) -> bool) {
        self.0.retain(|_, (name, _)| keep(name));
    }

    pub fn get(&self, name: &OsStr) -> Option<&OsStr> {
        self.0
            .get(&variable_key(name))
            .map(|(_, value)| value.as_os_str())
    }

    /// The block `CreateProcessW` takes with `CREATE_UNICODE_ENVIRONMENT`:
    /// `name=value` entries sorted by name without case, each ended by a NUL,
    /// the block by another. A name that is empty or holds `=` past its first
    /// character, or a NUL anywhere, is refused rather than cut short.
    pub fn block(&self) -> io::Result<Vec<u16>> {
        let mut block: Vec<u16> = Vec::new();
        for (name, value) in self.0.values() {
            let start = block.len();
            block.extend(name.encode_wide());
            let unusable = block.len() == start
                || block[start + 1..].contains(&u16::from(b'='))
                || block[start..].contains(&0);
            if unusable {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("environment name {name:?} is not usable"),
                ));
            }
            block.push(u16::from(b'='));
            let start = block.len();
            block.extend(value.encode_wide());
            if block[start..].contains(&0) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("environment value of {name:?} contains a NUL character"),
                ));
            }
            block.push(0);
        }
        if block.is_empty() {
            block.push(0);
        }
        block.push(0);
        Ok(block)
    }
}

/// A variable name as Windows compares it: without case.
pub fn variable_key(name: &OsStr) -> Vec<u16> {
    name.encode_wide()
        .map(|unit| {
            char::from_u32(unit.into())
                .and_then(|character| {
                    let mut upper = character.to_uppercase();
                    match (upper.next(), upper.next()) {
                        (Some(single), None) => u16::try_from(u32::from(single)).ok(),
                        _ => None,
                    }
                })
                .unwrap_or(unit)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_compare_without_case_and_the_block_is_sorted() {
        assert_eq!(
            variable_key(OsStr::new("Path")),
            variable_key(OsStr::new("PATH"))
        );
        assert_ne!(
            variable_key(OsStr::new("PATH")),
            variable_key(OsStr::new("PATHEXT"))
        );
        let mut environment = Environment::default();
        environment.set("path", "a");
        environment.set("Beta", "b");
        environment.set("PATH", "c");
        environment.set("=C:", "C:\\");
        let block = String::from_utf16(&environment.block().unwrap()).unwrap();
        assert_eq!(block, "=C:=C:\\\0Beta=b\0PATH=c\0\0");
        environment.remove(OsStr::new("beta"));
        assert_eq!(environment.get(OsStr::new("Path")), Some(OsStr::new("c")));
        environment.set("a=b", "x");
        assert!(environment.block().is_err());
    }
}
