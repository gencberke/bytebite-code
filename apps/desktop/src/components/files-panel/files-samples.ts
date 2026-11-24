// Fixed data for the pending Files tab fixtures (GEN-250).
import desktopBackdrop from '@/fixtures/assets/desktop-backdrop.svg'
import type { FileLineView, FileTreeRowView, FileViewerView } from './files-view'

type Row = Omit<FileTreeRowView, 'position' | 'siblings'>

const parentOf = (id: string) => id.slice(0, Math.max(0, id.lastIndexOf('/')))

/** Adds each row's ARIA position among the visible rows of its folder. */
function positioned(rows: Row[]): FileTreeRowView[] {
  return rows.map((row) => {
    const siblings = rows.filter((other) => parentOf(other.id) === parentOf(row.id))
    return { ...row, position: siblings.indexOf(row) + 1, siblings: siblings.length }
  })
}

const folder = (id: string, depth: number, extra: Partial<Row> = {}): Row => ({
  id,
  name: id.slice(id.lastIndexOf('/') + 1),
  depth,
  kind: 'folder',
  expanded: false,
  ...extra
})
const file = (id: string, depth: number, extra: Partial<Row> = {}): Row => ({
  id,
  name: id.slice(id.lastIndexOf('/') + 1),
  depth,
  kind: 'file',
  ...extra
})

const longName = 'a-very-long-file-name-for-the-provider-runtime-lifetime-and-background-tasks-draft.md'

/** A Project with every tree state at once: open and closed folders, a selected file, marks. */
export const treeRows: FileTreeRowView[] = positioned([
  folder('.github', 0),
  folder('apps', 0, { expanded: true, change: true }),
  folder('apps/desktop', 1, { expanded: true, change: true }),
  folder('apps/desktop/node_modules', 2, { ignored: true }),
  folder('apps/desktop/src', 2, { expanded: true, change: true }),
  folder('apps/desktop/src/components', 3, { expanded: true, change: true }),
  folder('apps/desktop/src/components/changes-panel', 4),
  folder('apps/desktop/src/components/files-panel', 4, { expanded: true, children: 'loading' }),
  folder('apps/desktop/src/components/side-panel', 4, { expanded: true, change: true }),
  file('apps/desktop/src/components/side-panel/panel-tabs.tsx', 5, { change: 'added' }),
  file('apps/desktop/src/components/side-panel/panel-tools.tsx', 5),
  file('apps/desktop/src/components/side-panel/side-panels.ts', 5, { change: 'modified', selected: true }),
  folder('apps/desktop/src/components/usage', 4, { expanded: true, children: 'error' }),
  folder('apps/desktop/src/fixtures', 3),
  file('apps/desktop/package.json', 2),
  folder('crates', 0),
  folder('docs', 0, { change: true }),
  folder('target', 0, { ignored: true }),
  file('.env.local', 0, { ignored: true }),
  file(longName, 0, { change: 'untracked' }),
  file('AGENTS.md', 0),
  file('Cargo.lock', 0, { change: 'modified' }),
  file('README.md', 0),
  file('old-notes.md', 0, { change: 'deleted' })
])

/** Deep nesting: the indent keeps going and the names keep their room by truncating. */
export const deepRows: FileTreeRowView[] = positioned([
  folder('crates', 0, { expanded: true, change: true }),
  folder('crates/engine', 1, { expanded: true, change: true }),
  folder('crates/engine/src', 2, { expanded: true, change: true }),
  folder('crates/engine/src/runtime', 3, { expanded: true, change: true }),
  folder('crates/engine/src/runtime/background', 4, { expanded: true, change: true }),
  folder('crates/engine/src/runtime/background/tasks', 5, { expanded: true, change: true }),
  folder('crates/engine/src/runtime/background/tasks/output', 6, { expanded: true, change: true }),
  folder('crates/engine/src/runtime/background/tasks/output/tail', 7, { expanded: true, change: true }),
  file('crates/engine/src/runtime/background/tasks/output/tail/bounded_tail.rs', 8, {
    change: 'modified',
    selected: true
  }),
  file('crates/engine/src/runtime/background/tasks/output/tail/mod.rs', 8),
  file('crates/engine/src/runtime/background/tasks/output/tail/dropped_bytes_counter_tests.rs', 8),
  file('crates/engine/src/runtime/background/tasks/output/mod.rs', 7),
  file('crates/engine/src/runtime/mod.rs', 4),
  file('crates/engine/Cargo.toml', 2)
])

const source = `import type { PanelTabId } from './panel-tabs-view'

/** One Session's side panel: whether it is open, and the tab it shows. */
export type SidePanel = { open: boolean; tab: PanelTabId }

const closed: SidePanel = { open: false, tab: 'changes' }

// A Session that never opened its panel opens on Changes.
export const sidePanelOf = (panels: SidePanels, sessionId: string) =>
  panels[sessionId] ?? closed

/** The panel button: opens on the tab the Session showed last. */
export function toggleSidePanel(panels: SidePanels, sessionId: string): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  return { ...panels, [sessionId]: { ...panel, open: !panel.open } }
}

/** A file link in chat: Files, at the linked line. */
export function showFile(panels: SidePanels, sessionId: string, path: string, line: number): SidePanels {
  return { ...panels, [sessionId]: { open: true, tab: 'files', file: { path, line } } }
}

/** ⌘⇧D: Changes, or closes the panel when it already shows Changes. */
export function toggleChanges(panels: SidePanels, sessionId: string): SidePanels {
  const panel = sidePanelOf(panels, sessionId)
  return panel.open && panel.tab === 'changes'
    ? { ...panels, [sessionId]: { ...panel, open: false } }
    : { ...panels, [sessionId]: { open: true, tab: 'changes' } }
}`

const lines = (text: string, first = 1): FileLineView[] =>
  text.split('\n').map((line, index) => ({
    number: first + index,
    text: line,
    comment: /^\s*(\/\/|\/\*\*|\*)/.test(line)
  }))

const sourceLines = lines(source)

const largeSource = Array.from({ length: 28 }, (_, index) => {
  const n = 4_812 + index
  return index % 7 === 0
    ? `  // Generated entry ${n}`
    : `  { id: ${n}, path: 'fixtures/generated/entry-${n}.json', bytes: ${(n * 37) % 9_000} },`
}).join('\n')

const markdown = `# Background tasks

Work a provider keeps running after the tool call that started it.

- A task is **running**, **stopping** or **ended**.
- The output tail keeps the most recent 256 KiB.

Stop sends the provider's own stop for that one task.`

const path = 'apps/desktop/src/components/side-panel/side-panels.ts'

/** A file link in chat opened at lines 18–20. */
export const textFile: FileViewerView = {
  path,
  wrap: false,
  editor: 'VS Code',
  state: { kind: 'text', lines: sourceLines, highlight: { from: 18, to: 20 } }
}

/** A link to one line. */
export const lineFile: FileViewerView = {
  ...textFile,
  state: { kind: 'text', lines: sourceLines, highlight: { from: 11, to: 11 } }
}

/** Wrap turned on: long lines break at the panel's edge. */
export const wrappedFile: FileViewerView = { ...textFile, wrap: true }

export const largeFile: FileViewerView = {
  path: 'apps/desktop/src/fixtures/assets/generated-entries.ts',
  wrap: false,
  editor: 'Cursor',
  state: {
    kind: 'text',
    lines: lines(largeSource, 4_812),
    highlight: { from: 4_826, to: 4_826 },
    plain: { from: 4_800, to: 5_200 }
  }
}

export const loadingFile: FileViewerView = { ...textFile, state: { kind: 'loading' } }
export const deletedFile: FileViewerView = { ...textFile, path: 'old-notes.md', state: { kind: 'deleted' } }
export const binaryFile: FileViewerView = {
  ...textFile,
  path: 'apps/desktop/src-tauri/icons/icon.icns',
  state: { kind: 'binary', detail: '1.4 MB' }
}
export const outsideFile: FileViewerView = { ...textFile, path: '/etc/hosts', state: { kind: 'outside' } }
export const failedFile: FileViewerView = {
  ...textFile,
  state: { kind: 'error', message: 'Could not read this file. It may be locked or unreadable.' }
}
export const imageFile: FileViewerView = {
  ...textFile,
  path: 'apps/desktop/src/fixtures/assets/desktop-backdrop.svg',
  state: { kind: 'image', url: desktopBackdrop, detail: 'SVG · 2 KB' }
}
export const markdownPreview: FileViewerView = {
  ...textFile,
  path: 'docs/specs/background-tasks.md',
  state: { kind: 'markdown', source: lines(markdown), text: markdown, mode: 'preview' }
}
export const markdownSource: FileViewerView = {
  ...markdownPreview,
  state: { kind: 'markdown', source: lines(markdown), text: markdown, mode: 'source' }
}
export const systemEditorFile: FileViewerView = { ...textFile, editor: 'default app' }
