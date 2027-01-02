//! Passive document views over revision-pinned engine ranges. Never pass a
//! path, URL, file handle or relationship target to a platform document viewer.
pub(super) mod navigation;
pub(super) mod office;
mod pdf;
mod selection;
mod stream;
pub(super) mod view;
mod zoom;
pub(super) use stream::Frame;
pub(super) use zoom::Zoom;

pub(super) fn serve() -> bool {
    stream::serve().is_some()
}
use super::{LocalWorkspace, Page, Row, Style, worker};
use bytebite_code_contracts::{WorkspaceFileRead, WorkspacePreviewFormat as Format};
use std::{
    io::{self, Read, Seek, SeekFrom},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const MIB: usize = 1024 * 1024;
const CHUNK: usize = 256 * 1024;
const CHANGED: &str = "The document changed or is unavailable. Refresh Files to read it again.";
const LIMIT: &str =
    "This document exceeds the safe preview limit. Use a trusted viewer for the complete file.";
const INVALID: &str = "This document is damaged, encrypted or unsupported. Use a trusted viewer for the complete file.";
static WORKERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

#[derive(Clone)]
pub(super) struct Position {
    source: Arc<Source>,
    pub index: usize,
    pub count: usize,
    pub unit: &'static str,
    pdf: Option<Arc<stream::Stream>>,
    opened: bool,
}

struct Source {
    id: String,
    path: String,
    revision: String,
    binding: String,
    size: u64,
    format: Format,
}

impl Position {
    pub fn first(result: WorkspaceFileRead, format: Format) -> Result<Self, String> {
        let size = result.size_bytes.filter(|size| *size > 0).ok_or(CHANGED)?;
        let max = match format {
            Format::Pdf => 256 * MIB,
            Format::Docx | Format::Pptx | Format::Xlsx => 32 * MIB,
            _ => return Err(INVALID.into()),
        };
        if size > max as u64 {
            return Err(format!(
                "Preview supports files up to {} MiB. Use a trusted viewer for larger files.",
                max / MIB
            ));
        }
        if result.session_id.is_empty()
            || result
                .workspace_binding
                .as_deref()
                .is_none_or(str::is_empty)
            || result.revision.as_deref().is_none_or(str::is_empty)
            || result.path.is_empty()
        {
            return Err(CHANGED.into());
        }
        let source = Source {
            id: result.session_id,
            path: result.path,
            revision: result.revision.ok_or(CHANGED)?,
            binding: result.workspace_binding.ok_or(CHANGED)?,
            size,
            format,
        };
        let unit = match format {
            Format::Pptx => "Slide",
            Format::Xlsx => "Sheet",
            _ => "Page",
        };
        Ok(Self {
            source: Arc::new(source),
            index: 0,
            count: 1,
            unit,
            pdf: None,
            opened: false,
        })
    }

    pub async fn read(mut self, engine: LocalWorkspace, index: usize) -> Result<Page, String> {
        if index >= self.count {
            return Err(INVALID.into());
        }
        self.index = index;
        if self.source.format == Format::Pdf {
            let stream = match self.pdf.take() {
                Some(stream) => stream,
                None => Arc::new(stream::Stream::open(&engine, &self.source).await?),
            };
            self.count = stream.count;
            let mut page = Page::new(&self.source.path);
            // Opening only reads the index. Even the first page is rendered
            // by the visible list and can fail independently or be retried.
            if self.opened {
                page.raster = Some(stream.draw(&engine, &self.source, index).await?);
            }
            self.pdf = Some(stream);
            return Ok(self.finish(page));
        }
        let cancel = Cancel(Arc::new(AtomicBool::new(false)));
        let guard = Budget {
            cancel: cancel.0.clone(),
            deadline: Instant::now() + Duration::from_secs(15),
        };
        // A rapid jump can supersede both slide workers before the next
        // cancellation check. Wait for a slot without queuing blocking jobs.
        let busy = "Other previews are still loading. Try again shortly.";
        let permit = if self.opened && self.source.format == Format::Pptx {
            WORKERS.acquire().await.map_err(|_| busy)?
        } else {
            WORKERS.try_acquire().map_err(|_| busy)?
        };
        guard.check()?;
        let result = worker(move || {
            let _permit = permit;
            let mut page = Page::new(&self.source.path);
            let input = Ranges::new(engine, self.source.clone(), guard.clone());
            office::read(input, &guard, &mut self, &mut page)?;
            guard.check()?;
            if page.rows.is_empty() && self.source.format == Format::Xlsx {
                page.message("No readable text on this page.");
            }
            Ok(self.finish(page))
        })
        .await;
        drop(cancel);
        result
    }

    fn finish(mut self, mut page: Page) -> Page {
        self.opened = true;
        page.subtitle = self.label(self.index);
        page.binding = Some(self.source.binding.clone());
        page.revision = Some(self.source.revision.clone());
        page.checked = true;
        page.document = Some(self);
        page
    }

    /// An open PDF owns one of the few document workers.
    pub fn holds_worker(&self) -> bool {
        self.pdf.is_some()
    }

    /// "12 pages", or nothing while that is not known.
    pub fn length(&self) -> String {
        let unit = self.unit.to_lowercase();
        match self.count {
            _ if !self.opened => String::new(),
            1 => format!("1 {unit}"),
            count => format!("{count} {unit}s"),
        }
    }

    pub fn format(&self) -> Format {
        self.source.format
    }

    pub fn bytes(&self) -> u64 {
        self.source.size
    }

    pub fn label(&self, index: usize) -> String {
        if self.count > 1 {
            format!("{} {} of {}", self.unit, index + 1, self.count)
        } else {
            format!("{:?}", self.source.format).to_uppercase()
        }
    }
}

struct Cancel(Arc<AtomicBool>);
impl Drop for Cancel {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

#[derive(Clone)]
struct Budget {
    cancel: Arc<AtomicBool>,
    deadline: Instant,
}
impl Budget {
    fn check(&self) -> Result<(), String> {
        if self.cancel.load(Ordering::Acquire) || Instant::now() > self.deadline {
            return Err("The document preview timed out or was cancelled.".into());
        }
        Ok(())
    }
}

struct Ranges {
    engine: LocalWorkspace,
    source: Arc<Source>,
    budget: Budget,
    runtime: tokio::runtime::Handle,
    position: u64,
    start: u64,
    window: Vec<u8>,
    reads: usize,
}
impl Ranges {
    fn new(engine: LocalWorkspace, source: Arc<Source>, budget: Budget) -> Self {
        Self {
            engine,
            source,
            budget,
            runtime: tokio::runtime::Handle::current(),
            position: 0,
            start: 0,
            window: vec![],
            reads: 0,
        }
    }
    fn fetch(&self, start: u64, len: usize) -> Result<Vec<u8>, String> {
        self.budget.check()?;
        let (bytes, size) = self
            .runtime
            .block_on(self.engine.read_workspace_file_range(
                self.source.id.clone(),
                self.source.path.clone(),
                start,
                len,
                Some(self.source.revision.clone()),
            ))
            .map_err(|_| CHANGED)?;
        self.budget.check()?;
        if size != self.source.size || bytes.len() != len {
            return Err(CHANGED.into());
        }
        Ok(bytes)
    }
    fn verify(&self) -> Result<(), String> {
        self.fetch(0, 1).map(|_| ())
    }
}

impl Read for Ranges {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.budget.check().map_err(io::Error::other)?;
        if out.is_empty() || self.position >= self.source.size {
            return Ok(0);
        }
        if self.position < self.start || self.position - self.start >= self.window.len() as u64 {
            self.reads += 1;
            if self.reads > 256 {
                return Err(io::Error::other(LIMIT));
            }
            let start = self.position / CHUNK as u64 * CHUNK as u64;
            let length = CHUNK.min((self.source.size - start) as usize);
            self.window = self.fetch(start, length).map_err(io::Error::other)?;
            self.start = start;
        }
        let offset = (self.position - self.start) as usize;
        let len = out.len().min(self.window.len() - offset);
        out[..len].copy_from_slice(&self.window[offset..offset + len]);
        self.position += len as u64;
        Ok(len)
    }
}
impl Seek for Ranges {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let next = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.position.checked_add_signed(n),
            SeekFrom::End(n) => self.source.size.checked_add_signed(n),
        };
        self.position = next
            .filter(|pos| *pos <= self.source.size)
            .ok_or_else(|| io::Error::other(INVALID))?;
        Ok(self.position)
    }
}

impl Page {
    pub(super) fn table_row(&mut self, index: String, cells: Vec<String>) {
        self.code = true;
        let mut row = Row::new("", Style::Code).note(index);
        row.cells = Some(cells);
        self.rows.push(row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::WorkspaceFileContent;

    #[test]
    fn a_document_must_have_a_bounded_size_and_a_live_revision_before_any_range_read() {
        let mut read = WorkspaceFileRead {
            session_id: "local".into(),
            path: "paper.pdf".into(),
            workspace_binding: Some("root".into()),
            revision: Some("one".into()),
            size_bytes: Some(256 * MIB as u64),
            content: WorkspaceFileContent::Preview {
                format: Format::Pdf,
            },
        };
        assert!(Position::first(read.clone(), Format::Pdf).is_ok());
        read.size_bytes = Some(256 * MIB as u64 + 1);
        assert!(Position::first(read.clone(), Format::Pdf).is_err());
        read.size_bytes = Some(2048);
        read.revision = Some(String::new());
        assert!(Position::first(read.clone(), Format::Pdf).is_err());
        read.revision = Some("two".into());
        read.workspace_binding = None;
        assert!(Position::first(read, Format::Pdf).is_err());
    }
}
