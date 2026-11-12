// Fixed data for diff fixtures. `lines` turns a "+", "-" or " " prefixed block into numbered lines.
import type { DiffHunkView, DiffLineView, FileChangeView } from './timeline-view'

function lines(startOld: number, startNew: number, block: string): DiffHunkView {
  let oldNumber = startOld
  let newNumber = startNew
  return block.split('\n').map((raw): DiffLineView => {
    const text = raw.slice(1)
    if (raw.startsWith('+')) return { kind: 'added', newNumber: newNumber++, text }
    if (raw.startsWith('-')) return { kind: 'removed', oldNumber: oldNumber++, text }
    return { kind: 'context', oldNumber: oldNumber++, newNumber: newNumber++, text }
  })
}

export const editedFile: FileChangeView = {
  path: 'src/pty/reader.rs',
  change: 'modified',
  additions: 6,
  deletions: 2,
  hunks: [
    lines(
      12,
      12,
      [
        ' pub fn pump(&mut self) -> io::Result<()> {',
        '-    let n = self.inner.read(&mut self.buf)?;',
        '-    self.queue.extend_from_slice(&self.buf[..n]);',
        '+    if self.queue.len() > HIGH_WATER {',
        '+        self.paused = true;',
        '+        return Ok(());',
        '+    }',
        '+    let n = self.inner.read(&mut self.buf)?;',
        '+    self.queue.extend_from_slice(&self.buf[..n]);',
        '     Ok(())'
      ].join('\n')
    ),
    lines(118, 122, [' fn resume(&mut self) {', '     self.paused = false;', ' }'].join('\n'))
  ]
}

export const createdFile: FileChangeView = {
  path: 'src/pty/backpressure.rs',
  change: 'added',
  additions: 4,
  deletions: 0,
  hunks: [lines(0, 1, ['+pub const HIGH_WATER: usize = 64 * 1024;', '+pub const LOW_WATER: usize = 16 * 1024;', '+', '+pub struct Backpressure;'].join('\n'))]
}

export const deletedFile: FileChangeView = {
  path: 'tmp.txt',
  change: 'deleted',
  additions: 0,
  deletions: 1,
  hunks: [lines(1, 0, '-scratch')]
}

export const renamedFile: FileChangeView = {
  path: 'docs/bar.txt',
  previousPath: 'docs/foo.txt',
  change: 'renamed',
  additions: 0,
  deletions: 0,
  hunks: []
}

export const manyFiles: FileChangeView[] = [
  editedFile,
  createdFile,
  deletedFile,
  renamedFile,
  ...['src/engine/session.rs', 'src/engine/turn.rs', 'src/engine/request.rs'].map(
    (path): FileChangeView => ({
      path,
      change: 'modified',
      additions: 3,
      deletions: 1,
      hunks: [lines(40, 40, [' fn apply(&mut self) {', '-    todo!()', '+    self.state = next;', '+    self.seq += 1;', '+    Ok(())', ' }'].join('\n'))]
    })
  )
]
