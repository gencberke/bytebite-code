//! The command line a process is created with. No shell sees it: the C
//! runtime and `CommandLineToArgvW` split it back into exactly the program and
//! the arguments given.
use std::{ffi::OsStr, fmt, os::windows::ffi::OsStrExt};

/// The longest command line `CreateProcessW` accepts, its NUL included.
pub const COMMAND_LINE_LIMIT: usize = 32_767;

const BACKSLASH: u16 = b'\\' as u16;
const QUOTE: u16 = b'"' as u16;

/// Why a command line cannot be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandLineError {
    /// The program or an argument contains a NUL, which would cut it short.
    Nul,
    /// The program name contains a quote, which would end it early.
    QuoteInProgram,
    /// The line is longer than Windows accepts.
    TooLong,
}

impl fmt::Display for CommandLineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Nul => "a launch argument contains a NUL character",
            Self::QuoteInProgram => "the program name contains a quote",
            Self::TooLong => "the launch arguments exceed the Windows command-line limit",
        })
    }
}

impl std::error::Error for CommandLineError {}

/// `program` in quotes, then each argument quoted where it needs it, ended by
/// a NUL.
pub fn command_line<'a>(
    program: &OsStr,
    arguments: impl IntoIterator<Item = &'a OsStr>,
) -> Result<Vec<u16>, CommandLineError> {
    let mut line: Vec<u16> = vec![QUOTE];
    for unit in program.encode_wide() {
        match unit {
            0 => return Err(CommandLineError::Nul),
            QUOTE => return Err(CommandLineError::QuoteInProgram),
            _ => line.push(unit),
        }
    }
    line.push(QUOTE);
    for argument in arguments {
        let argument: Vec<u16> = argument.encode_wide().collect();
        if argument.contains(&0) {
            return Err(CommandLineError::Nul);
        }
        line.push(u16::from(b' '));
        append_argument(&mut line, &argument);
    }
    if line.len() >= COMMAND_LINE_LIMIT {
        return Err(CommandLineError::TooLong);
    }
    line.push(0);
    Ok(line)
}

/// Quote one argument: backslashes are literal except before a quote, where
/// they and the quote are escaped, and before the closing quote.
fn append_argument(line: &mut Vec<u16>, argument: &[u16]) {
    let quoted = argument.is_empty()
        || argument
            .iter()
            .any(|unit| b" \t\n\x0b\"".map(u16::from).contains(unit));
    if !quoted {
        line.extend_from_slice(argument);
        return;
    }
    line.push(QUOTE);
    let mut backslashes = 0;
    for &unit in argument {
        if unit == BACKSLASH {
            backslashes += 1;
        } else {
            if unit == QUOTE {
                line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));
            }
            backslashes = 0;
        }
        line.push(unit);
    }
    line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
    line.push(QUOTE);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the C runtime's argument parser makes of the line, for the rules
    /// `append_argument` relies on.
    fn split(line: &[u16]) -> Vec<String> {
        let text = String::from_utf16(&line[..line.len() - 1]).unwrap();
        let mut arguments = vec![];
        let mut chars = text.chars().peekable();
        // The program name: up to its closing quote.
        assert_eq!(chars.next(), Some('"'));
        for character in chars.by_ref() {
            if character == '"' {
                break;
            }
        }
        loop {
            while chars.peek().is_some_and(|c| *c == ' ' || *c == '\t') {
                chars.next();
            }
            if chars.peek().is_none() {
                break;
            }
            let mut argument = String::new();
            let mut quoted = false;
            loop {
                let mut backslashes = 0;
                while chars.peek() == Some(&'\\') {
                    chars.next();
                    backslashes += 1;
                }
                match chars.peek() {
                    Some('"') => {
                        argument.extend(std::iter::repeat_n('\\', backslashes / 2));
                        chars.next();
                        if backslashes % 2 == 1 {
                            argument.push('"');
                        } else {
                            quoted = !quoted;
                        }
                    }
                    Some(' ' | '\t') if !quoted => {
                        argument.extend(std::iter::repeat_n('\\', backslashes));
                        break;
                    }
                    None => {
                        argument.extend(std::iter::repeat_n('\\', backslashes));
                        break;
                    }
                    Some(_) => {
                        argument.extend(std::iter::repeat_n('\\', backslashes));
                        argument.push(chars.next().unwrap());
                    }
                }
            }
            arguments.push(argument);
        }
        arguments
    }

    #[test]
    fn arguments_survive_spaces_quotes_and_backslashes() {
        let arguments = [
            "plain",
            "two words",
            "quote\"inside",
            "trailing\\",
            "back\\\\\"slash",
            "",
            "tab\there",
            "C:\\path with space\\",
        ];
        let line = command_line(
            OsStr::new("C:\\bin\\provider.exe"),
            arguments.iter().map(OsStr::new),
        )
        .unwrap();
        assert_eq!(split(&line), arguments);
        let program = OsStr::new("C:\\p.exe");
        assert_eq!(
            command_line(program, [OsStr::new("a\0b")]),
            Err(CommandLineError::Nul)
        );
        assert_eq!(
            command_line(OsStr::new("C:\\a\"b.exe"), []),
            Err(CommandLineError::QuoteInProgram)
        );
        let long = "x".repeat(COMMAND_LINE_LIMIT);
        assert_eq!(
            command_line(program, [OsStr::new(&long)]),
            Err(CommandLineError::TooLong)
        );
    }
}
