use super::*;
use bytebite_code_owned_process::{
    Environment, PseudoConsole, command_line, create_job, pipe, terminate_job, wait,
};
use std::{io, os::windows::io::OwnedHandle};
pub(super) struct Process {
    job: OwnedHandle,
    process: OwnedHandle,
    console: PseudoConsole,
}
impl Process {
    pub(super) fn start(r: &Request, cols: u16, rows: u16) -> io::Result<(Self, File, File)> {
        let job = create_job(None)?;
        let (input, writer) = pipe()?;
        let (reader, output) = pipe()?;
        let console = PseudoConsole::new(&input, &output, cols as i16, rows as i16)?;
        drop(input);
        drop(output);
        let shell =
            PathBuf::from(std::env::var_os("SystemRoot").ok_or_else(|| io::Error::other(FAILED))?)
                .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let mut args = vec![std::ffi::OsStr::new("-NoLogo")];
        if cfg!(test) {
            args.push(std::ffi::OsStr::new("-NoProfile"))
        }
        let command = command_line(shell.as_os_str(), args).map_err(io::Error::other)?;
        let environment = Environment::inherited().block()?;
        let child = console.start_suspended(&shell, command, &environment, &r.workspace, &job)?;
        r.check().map_err(io::Error::other)?;
        child.thread.resume()?;
        Ok((
            Self {
                job,
                process: child.process,
                console,
            },
            File::from(reader),
            File::from(writer),
        ))
    }
    pub(super) fn resize(&self, cols: u16, rows: u16) -> bool {
        self.console.resize(cols as i16, rows as i16)
    }
    pub(super) fn exited(&self) -> bool {
        wait(&self.process, Duration::ZERO)
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        // End the job before ClosePseudoConsole. Its output is drained by the
        // terminal reader until the console closes both ends.
        let _ = terminate_job(&self.job, 1);
    }
}
