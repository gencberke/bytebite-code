import type {
  DirectoryRead,
  MarkdownMode,
  ReadingAnchor,
  VisibleWorkspaceFiles,
  WorkspaceChatImage,
  WorkspaceFilesSource
} from '../app-source/workspace-files-source'
import type { SidePanelSource } from '../app-source/side-panel-source'
import type {
  EngineEvent,
  ListWorkspaceDirectoryRequest,
  SessionSummary,
  Snapshot,
  WorkspaceDirectoryEntry,
  WorkspaceDirectoryPage
} from '../generated/contracts'
import { canOpenFileTab, closePanelTab } from '../components/side-panel/side-panels.ts'
import { WorkspacePreviewBudget, type BudgetedPreview } from './workspace-preview-budget.ts'
import { foldersOverlap } from './workspace-folders.ts'
import { previewResult, readFile, type FileQuery } from './workspace-file-read.ts'

type Folder = DirectoryRead & { stale?: boolean; pages: number; used: number }
type Preview = BudgetedPreview & {
  loaded?: boolean
  target?: Extract<VisibleWorkspaceFiles, { kind: 'file' }>
}
/** `invalidated`: the workspace may have changed while this read was in flight. */
type ChatImageRead = { pending: boolean; used: number; image?: WorkspaceChatImage; invalidated?: boolean }
type SessionFiles = {
  workspace: string
  binding?: string
  unavailable?: boolean
  folders: Map<string, Folder>
  expanded: Set<string>
  files: Map<string, Preview>
  images: Map<string, ChatImageRead>
  imageScope: object
  imageRetryNeeded: boolean
  selected?: string
  scrollTop: number
  search?: string
}

const emptyTree = { folders: new Map<string, DirectoryRead>(), expanded: new Set<string>(), scrollTop: 0 }
const chatImageBudget = 32 * 1024 * 1024
const chatImageLimit = 64
const chatImageTypes = new Set(['image/png', 'image/jpeg', 'image/gif', 'image/webp'])
const inactiveDirectoryLimit = 20_000
const ancestors = (path: string) => (path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '')

/** The entries already shown when a new read lists the same ones, so a refresh that finds no change is seen as none. */
function keepEntries(shown: WorkspaceDirectoryEntry[] | undefined, read: WorkspaceDirectoryEntry[]) {
  const same =
    shown?.length === read.length &&
    shown.every((entry, index) => {
      const next = read[index]!
      return (
        entry.path === next.path &&
        entry.name === next.name &&
        entry.kind === next.kind &&
        entry.ignored === next.ignored
      )
    })
  return same ? shown : read
}

// Sessions can invalidate a sibling workspace without ever opening Files.
// Keep only the workspace identity and settlement fence until the first use.
type Workspace = { workspace: string; settledPosition: number }

export class RealWorkspaceFiles implements WorkspaceFilesSource {
  private readonly workspaces = new Map<string, Workspace>()
  private readonly sessions = new Map<string, SessionFiles>()
  private readonly previews: WorkspacePreviewBudget
  private epoch?: string
  private visible?: VisibleWorkspaceFiles
  private listeners = new Set<() => void>()
  private revision = 0
  private clock = 0
  private inFlight = new Set<string>()
  private waiting = new Map<string, () => Promise<void>>()
  private closed = false
  private syncing = false

  private readonly directory: (request: ListWorkspaceDirectoryRequest) => Promise<WorkspaceDirectoryPage>
  private readonly query: FileQuery
  private readonly panels: SidePanelSource
  private readonly markdown: { read(): MarkdownMode; save(mode: MarkdownMode): void }

  constructor(
    directory: (request: ListWorkspaceDirectoryRequest) => Promise<WorkspaceDirectoryPage>,
    query: FileQuery,
    panels: SidePanelSource,
    markdown: { read(): MarkdownMode; save(mode: MarkdownMode): void },
    previews = new WorkspacePreviewBudget()
  ) {
    this.directory = directory
    this.query = query
    this.panels = panels
    this.markdown = markdown
    this.previews = previews
  }

  version = () => this.revision
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  private publish() {
    this.revision++
    for (const listener of this.listeners) listener()
  }
  tree: WorkspaceFilesSource['tree'] = (id) =>
    this.sessions.get(id) ?? { ...emptyTree, workspace: this.workspaces.get(id)?.workspace }
  file = (id: string, path: string) => this.sessions.get(id)?.files.get(path)

  snapshot(
    snapshot: Pick<Snapshot, 'epoch'> & { sessions: readonly Pick<SessionSummary, 'id' | 'workspace'>[] },
    reconcileTabs = true
  ) {
    const epochChanged = this.epoch !== undefined && this.epoch !== snapshot.epoch
    this.epoch = snapshot.epoch
    let changed = false
    const ids = new Set(snapshot.sessions.map(({ id }) => id))
    for (const id of this.workspaces.keys()) {
      if (!ids.has(id)) {
        this.workspaces.delete(id)
        this.sessions.delete(id)
        this.clearWaiting(id)
        changed = true
      }
    }
    this.dropClosedTabs()
    for (const { id, workspace } of snapshot.sessions) {
      const before = this.workspaces.get(id)
      if (before && !epochChanged && before.workspace === workspace) continue
      this.resetSession(id, workspace)
      if (before) this.clearFileTabs(id, reconcileTabs)
      changed = true
    }
    if (changed || this.syncing) {
      this.syncing = false
      this.publish()
      this.activate()
    }
  }

  private clearWaiting(id: string) {
    if (!this.waiting.size) return
    const prefix = JSON.stringify([id]).slice(0, -1) + ','
    for (const key of this.waiting.keys()) {
      if (key.startsWith(prefix)) this.waiting.delete(key)
    }
  }

  private resetSession(id: string, workspace: string, binding?: string) {
    this.clearWaiting(id)
    this.sessions.delete(id)
    this.workspaces.set(id, { workspace, settledPosition: -1 })
    if (binding) this.openSession(id, binding)
  }

  private openSession(id: string, binding?: string) {
    const previous = this.sessions.get(id)
    if (previous) return previous
    const entry = this.workspaces.get(id)
    if (!entry) return
    const session: SessionFiles = {
      workspace: entry.workspace,
      binding,
      folders: new Map(),
      expanded: new Set(),
      files: new Map(),
      images: new Map(),
      imageScope: entry,
      imageRetryNeeded: false,
      scrollTop: 0
    }
    this.sessions.set(id, session)
    return session
  }

  private clearFileTabs(id: string, reconcileTabs = true) {
    // The window reconciles the persisted tabs once. Every pane drops its own stale preview.
    if (this.visible?.sessionId === id && this.visible.kind === 'file') this.visible = undefined
    if (!reconcileTabs) return
    const all = this.panels.read()
    const panel = all[id]
    if (!panel?.tabs.some((tab) => tab.kind === 'file')) return
    const tabs = panel.tabs.filter((tab) => tab.kind !== 'file')
    if (!tabs.length) tabs.push({ kind: 'new', id: 'new' })
    this.panels.save({
      ...all,
      [id]: { ...panel, tabs, activeTabId: tabs.find((tab) => tab.id === panel.activeTabId)?.id ?? tabs[0]!.id }
    })
  }

  private dropClosedTabs = () => {
    if (!this.sessions.size) return
    const panels = this.panels.read()
    for (const [id, session] of this.sessions) {
      const tabs = panels[id]?.tabs
      for (const path of session.files.keys()) {
        if (!tabs?.some((tab) => tab.kind === 'file' && tab.path === path)) session.files.delete(path)
      }
    }
  }

  start() {
    const disconnect = this.previews.connect(this.inactivePreviews)
    const unsubscribe = this.panels.subscribe(this.dropClosedTabs)
    return () => {
      unsubscribe()
      disconnect()
    }
  }

  event(event: EngineEvent) {
    const update = event.update
    // The engine names every Session in the switched worktree, by worktree identity.
    if (update.kind === 'checkoutSwitched') for (const id of update.sessionIds) this.invalidateSession(id)
    else if (update.kind === 'turnChanged' && ['completed', 'failed', 'interrupted'].includes(update.turn.status)) {
      const origin = this.workspaces.get(update.sessionId)
      if (!origin?.workspace || update.turn.position <= origin.settledPosition) return
      origin.settledPosition = update.turn.position
      // A Turn can write anywhere in its folder, and a Session above or below it shows the same files.
      for (const [id, session] of this.sessions) {
        if (session.workspace && foldersOverlap(session.workspace, origin.workspace)) this.invalidateSession(id)
      }
    }
  }
  resync() {
    this.syncing = true
    this.waiting.clear()
    for (const [id, session] of this.sessions) {
      this.sessions.set(id, {
        ...session,
        images: new Map(),
        imageScope: {},
        imageRetryNeeded: false,
        folders: new Map(
          [...session.folders].map(([path, folder]) => [path, { ...folder, pending: false, stale: true }])
        ),
        files: new Map([...session.files].map(([path, file]) => [path, { ...file, pending: false, stale: true }]))
      })
    }
    this.publish()
  }
  close() {
    this.closed = true
    this.waiting.clear()
    this.workspaces.clear()
    this.sessions.clear()
    this.publish()
    this.listeners.clear()
  }

  setVisible = (target?: VisibleWorkspaceFiles) => {
    const previous = this.visible
    this.visible = target
    // A queued preview has no worker yet. Keep its tab and reading metadata
    // for activation, and leave already running reads in their slots.
    if (
      previous?.kind === 'file' &&
      (target?.kind !== 'file' || target.sessionId !== previous.sessionId || target.path !== previous.path)
    ) {
      const { sessionId, path } = previous
      const file = this.file(sessionId, path)
      if (file && this.waiting.delete(JSON.stringify([sessionId, 'file', path]))) {
        file.pending = false
        file.stale = true
        this.publish()
      }
    }
    if (
      previous?.sessionId !== target?.sessionId ||
      previous?.kind !== target?.kind ||
      (target?.kind === 'file' &&
        previous?.kind === 'file' &&
        (previous.path !== target.path || previous.reveal !== target.reveal || previous.deleted !== target.deleted))
    ) {
      this.trim()
      this.activate()
    }
  }

  private activate() {
    const target = this.visible
    if (!target || this.syncing) return
    const session = this.openSession(target.sessionId)
    if (!session) return
    if (target.kind === 'files') {
      for (const path of ['', ...session.expanded]) {
        if (!this.expandedPath(session, path)) continue
        const folder = session.folders.get(path)
        if (!folder || folder.stale) this.readFolder(target.sessionId, path)
        else folder.used = ++this.clock
      }
    } else {
      const previous = session.files.get(target.path)
      const positioned =
        target.line !== undefined &&
        (!previous ||
          previous.target?.line !== target.line ||
          previous.target?.endLine !== target.endLine ||
          previous.target?.reveal !== target.reveal)
      if (previous) previous.used = this.previews.touch()
      if (!previous || previous.stale || positioned || previous.target?.deleted !== target.deleted)
        this.readPreview(target, positioned)
    }
  }

  private expandedPath(session: SessionFiles, path: string) {
    while (path) {
      if (!session.expanded.has(path)) return false
      path = ancestors(path)
    }
    return true
  }

  invalidateSession = (id: string) => {
    const session = this.sessions.get(id)
    if (!session) return
    for (const folder of session.folders.values()) folder.stale = true
    for (const file of session.files.values()) file.stale = true
    let retryImages = session.imageRetryNeeded
    session.imageRetryNeeded = false
    for (const [path, read] of session.images) {
      if (read.pending) read.invalidated = true
      else if (!read.image) {
        session.images.delete(path)
        retryImages = true
      }
    }
    if (retryImages) {
      session.imageScope = {}
      this.publish()
    }
    if (this.visible?.sessionId === id) this.activate()
  }
  refreshFiles = (id: string) => {
    if (this.visible?.sessionId === id && this.visible.kind === 'files') this.invalidateSession(id)
  }
  refreshFolder = (id: string, path: string) =>
    this.readFolder(id, path, this.sessions.get(id)?.folders.get(path)?.retryMore)
  loadMore = (id: string, path: string) => this.readFolder(id, path, true)
  refreshFile = (id: string, path: string) => {
    if (this.visible?.kind === 'file' && this.visible.sessionId === id && this.visible.path === path)
      this.readPreview(this.visible)
  }

  toggleFolder = (id: string, path: string) => {
    const session = this.openSession(id)
    if (!session) return
    if (session.expanded.has(path)) session.expanded.delete(path)
    else {
      session.expanded.add(path)
      for (const folder of new Set([path, ...session.expanded])) {
        if ((folder !== path && !folder.startsWith(path + '/')) || !this.expandedPath(session, folder)) continue
        const cached = session.folders.get(folder)
        if (!cached || cached.stale) this.readFolder(id, folder)
        else cached.used = ++this.clock
      }
    }
    this.trim()
    this.publish()
  }
  collapseFolders = (id: string) => {
    this.sessions.get(id)?.expanded.clear()
    this.trim()
    this.publish()
  }
  selectPath = (id: string, path: string) => {
    const session = this.openSession(id)
    if (session) {
      session.selected = path
      this.publish()
    }
  }
  rememberTreeSearch = (id: string, query: string) => {
    const session = this.openSession(id)
    if (session) session.search = query
  }
  rememberTreeScroll = (id: string, top: number) => {
    const session = this.openSession(id)
    if (session) session.scrollTop = top
  }
  setWrap = (id: string, path: string, wrap: boolean) => {
    const file = this.file(id, path)
    if (file) {
      file.wrap = wrap
      this.publish()
    }
  }
  setTableSource = (id: string, path: string, source: boolean) => {
    const file = this.file(id, path)
    if (!file) return
    file.tableSource = source
    this.refreshFile(id, path)
  }
  setMode = (id: string, path: string, mode: MarkdownMode) => {
    const file = this.file(id, path)
    if (file) {
      file.mode = mode
      this.markdown.save(mode)
      this.publish()
    }
  }
  rememberFilePosition = (id: string, path: string, anchor: ReadingAnchor | undefined, reveal?: number) => {
    const file = this.file(id, path)
    if (file) {
      file.anchor = anchor
      if (reveal !== undefined) file.handledReveal = reveal
    }
  }

  private schedule(key: string, run: () => Promise<void>) {
    this.waiting.set(key, run)
    this.pump()
  }
  private pump() {
    if (this.closed) return
    for (const [key, run] of this.waiting) {
      if (this.inFlight.size >= 4) break
      if (this.inFlight.has(key)) continue
      this.waiting.delete(key)
      this.inFlight.add(key)
      void run().finally(() => {
        this.inFlight.delete(key)
        this.pump()
      })
    }
  }

  chatImageScope = (id: string) =>
    this.syncing ? undefined : (this.sessions.get(id)?.imageScope ?? this.workspaces.get(id))
  chatImage = (id: string, path: string) => this.sessions.get(id)?.images.get(path)?.image

  loadChatImage = (id: string, path: string) => {
    const session = this.openSession(id)
    if (!session || this.syncing || this.closed) return
    const previous = session.images.get(path)
    if (previous) {
      previous.used = ++this.clock
      return
    }
    const cached = this.cachedChatImages()
    if (cached.length >= chatImageLimit) {
      const oldest = cached.find(({ read }) => !read.pending)
      if (!oldest) {
        session.imageRetryNeeded = true
        return
      }
      oldest.session.imageRetryNeeded = true
      oldest.images.delete(oldest.path)
      this.publish()
    }

    const read: ChatImageRead = { pending: true, used: ++this.clock }
    session.images.set(path, read)
    const current = () => this.sessions.get(id) === session && session.images.get(path) === read
    this.schedule(JSON.stringify([id, 'chat-image', path]), async () => {
      if (!current()) return
      try {
        const result = await this.query({ sessionId: id, path, line: null, endLine: null, cursor: null })
        if (!current()) return
        this.check(id, session, result)
        const content = result.content
        if (content.kind === 'workspaceUnavailable') {
          this.unavailable(session)
        } else if (content.kind === 'image' && chatImageTypes.has(content.mimeType)) {
          read.image = {
            src: `data:${content.mimeType};base64,${content.dataBase64}`,
            name: result.path,
            width: content.width,
            height: content.height
          }
        }
      } catch {
        // The conversation keeps its inline fallback for an unreadable image.
      } finally {
        if (this.sessions.get(id) === session) {
          read.pending = false
          // A read that began before an invalidation may have seen the image just before it was
          // written: it is not kept as the final answer, and the image is read once more.
          if (!read.image && read.invalidated && session.images.get(path) === read) {
            session.images.delete(path)
            session.imageScope = {}
          }
          let bytes = 0
          for (const { session: owner, images, path, read } of this.cachedChatImages().reverse()) {
            const size = (read.image?.src.length ?? 0) * 2
            if (bytes + size > chatImageBudget) {
              owner.imageRetryNeeded = true
              images.delete(path)
            } else bytes += size
          }
          this.publish()
        }
      }
    })
  }

  private cachedChatImages() {
    return [...this.sessions.values()]
      .flatMap((session) =>
        [...session.images].map(([path, read]) => ({ session, images: session.images, path, read }))
      )
      .sort((a, b) => a.read.used - b.read.used)
  }

  private check(id: string, session: SessionFiles, response: { sessionId: string; workspaceBinding: string | null }) {
    if (this.sessions.get(id) !== session || response.sessionId !== id) throw new Error()
    const binding = response.workspaceBinding
    if (!binding) throw new Error()
    if (session.binding && session.binding !== binding) {
      // Replace the session so reads already in flight cannot restore the old binding.
      this.resetSession(id, session.workspace, binding)
      this.clearFileTabs(id)
      this.publish()
      if (this.visible?.sessionId === id && this.visible.kind === 'files') this.activate()
      throw new Error()
    }
    session.binding = binding
  }
  private unavailable(session: SessionFiles) {
    session.unavailable = true
    if (session.images.size) session.imageRetryNeeded = true
    session.images.clear()
    session.folders.clear()
    session.expanded.clear()
    session.selected = undefined
    session.scrollTop = 0
    for (const [path, file] of session.files) {
      session.files.set(path, { ...file, result: undefined, pending: false, stale: true, failed: false })
    }
  }

  private readFolder(id: string, path: string, append = false) {
    const session = this.openSession(id)
    if (!session || this.syncing) return
    const previous = session.folders.get(path)
    if (append && (!previous?.page?.nextCursor || previous.pending)) return
    const folder: Folder = {
      ...previous,
      pages: previous?.pages ?? 1,
      used: ++this.clock,
      pending: true,
      error: undefined,
      stale: false,
      retryMore: false
    }
    session.folders.set(path, folder)
    const current = () => this.sessions.get(id) === session && session.folders.get(path) === folder
    this.publish()
    this.schedule(JSON.stringify([id, 'folder', path]), async () => {
      if (!current()) return
      try {
        let page = append ? previous?.page : undefined
        let remaining = append ? 1 : folder.pages
        let pages = append ? folder.pages : 0
        let restarted = false
        while (remaining-- > 0) {
          // Keep the requested page depth for reopening, but leave the read slots to the visible tab.
          if (this.visible?.kind !== 'files' || this.visible.sessionId !== id || !this.expandedPath(session, path)) {
            if (append) folder.pages++
            folder.stale = true
            return
          }
          const next = await this.directory({ sessionId: id, path, cursor: page?.nextCursor ?? null })
          if (!current()) return
          this.check(id, session, next)
          if (next.path !== path) throw new Error()
          if (next.outcome === 'workspaceUnavailable') {
            this.unavailable(session)
            session.folders.set('', { pending: false, pages: 1, used: folder.used, error: next.outcome })
            return
          }
          if (next.outcome === 'staleCursor' || (page && next.outcome === 'ready' && next.revision !== page.revision)) {
            if (restarted) {
              folder.error = 'staleCursor'
              return
            }
            restarted = true
            remaining = folder.pages + Number(append)
            page = undefined
            pages = 0
            continue
          }
          if (next.outcome !== 'ready') {
            folder.error = next.outcome
            return
          }
          page = { ...next, entries: [...(page?.entries ?? []), ...next.entries] }
          pages++
          if (!page.nextCursor) break
        }
        folder.page = page && { ...page, entries: keepEntries(folder.page?.entries, page.entries) }
        folder.pages = pages
        session.unavailable = false
        for (const entry of page?.entries ?? []) {
          const preview = session.files.get(entry.path)
          if (entry.kind === 'deleted' && preview) {
            session.files.set(entry.path, { ...preview, result: undefined, deleted: true, stale: true, pending: false })
            if (this.visible?.kind === 'file' && this.visible.sessionId === id && this.visible.path === entry.path)
              this.activate()
          }
        }
        if (page && !page.nextCursor) {
          const paths = new Set(page.entries.map((entry) => entry.path))
          for (const child of session.folders.keys()) {
            if (!child) continue
            const prefix = path ? path + '/' : ''
            if (!child.startsWith(prefix)) continue
            const immediate = prefix + child.slice(prefix.length).split('/')[0]
            if (!paths.has(immediate)) {
              session.folders.delete(child)
              session.expanded.delete(child)
            }
          }
          if (session.selected && ancestors(session.selected) === path && !paths.has(session.selected))
            session.selected = undefined
        }
      } catch {
        if (current()) folder.error = 'ioError'
      } finally {
        folder.pending = false
        folder.retryMore = append && !!folder.error
        if (this.sessions.get(id) === session) {
          this.trim()
          this.publish()
        }
      }
    })
  }

  private readPreview(target: Extract<VisibleWorkspaceFiles, { kind: 'file' }>, positioned = false) {
    const { sessionId: id, path } = target
    const session = this.sessions.get(id)
    if (!session || this.syncing) return
    const before = session.files.get(path)
    const file: Preview = {
      ...before,
      target,
      wrap: before?.wrap ?? false,
      used: this.previews.touch(),
      tableSource: positioned || (!before && target.line !== undefined) ? true : before?.tableSource,
      mode: positioned || (!before && target.line !== undefined) ? 'source' : (before?.mode ?? this.markdown.read()),
      pending: true,
      stale: false,
      failed: false
    }
    session.files.set(path, file)
    this.publish()
    const current = () => this.sessions.get(id) === session && session.files.get(path) === file
    this.schedule(JSON.stringify([id, 'file', path]), async () => {
      if (!current()) return
      try {
        const result = await readFile(
          async (request) => {
            if (!current()) throw new Error()
            const response = await this.query(request)
            if (!current()) throw new Error()
            this.check(id, session, response)
            return response
          },
          {
            sessionId: id,
            path,
            ...(/\.[ct]sv$/i.test(path) ? { tableSource: !!file.tableSource } : {}),
            line: target.line ?? null,
            endLine: target.endLine ?? null,
            cursor: null,
            ...(file.result?.content.kind === 'image' ? { knownImageSha256: file.result.content.sourceSha256 } : {})
          }
        )
        if (!current()) return
        if (result.revision && file.location?.revision !== result.revision)
          file.location = { revision: result.revision, index: 0, zoom: 1 }
        // Several revalidations can exceed the shared budget. An evicted
        // inactive tab will read its body on activation, not report a failure.
        if (result.content.kind === 'imageUnchanged' && file.stale && !file.result) return
        file.result = previewResult(result, file.result)
        file.positionedReveal = target.line === undefined ? undefined : (target.reveal ?? 0)
        const kind = file.result.content.kind
        const missing = kind === 'missing'
        file.deleted = missing && !!(target.deleted || file.deleted)
        file.absent = missing && !file.deleted && !!(file.loaded || file.absent)
        file.loaded ||= [
          'textComplete',
          'textWindow',
          'image',
          'binary',
          'preview',
          'table',
          'unsupportedEncoding',
          'unsupportedImage'
        ].includes(kind)
        if (kind === 'workspaceUnavailable') {
          this.unavailable(session)
          this.publish()
        } else {
          session.unavailable = false
          this.reconcileFileTab(id, session, path, file, kind === 'outsideWorkspace', result.path)
        }
      } catch {
        if (current()) {
          file.result = undefined
          file.failed = true
        }
      } finally {
        if (current()) {
          file.pending = false
          this.trim()
          this.publish()
        }
      }
    })
  }

  private reconcileFileTab(
    id: string,
    session: SessionFiles,
    path: string,
    file: Preview,
    outside: boolean,
    normalized: string
  ) {
    const all = this.panels.read()
    const panel = all[id]
    const tab = panel?.tabs.find((tab) => tab.kind === 'file' && tab.path === path)
    if (!panel || tab?.kind !== 'file') return

    // A path that the host normalized is now safe to persist as workspace-relative.
    const newPath = outside ? path : normalized || path
    if (!outside && newPath === path) return
    if (!outside && !canOpenFileTab(panel.tabs, newPath)) {
      const next = closePanelTab(all, id, tab.id)
      this.panels.save({ ...next, [id]: { ...next[id]!, fileLimitReached: true } })
      return
    }
    const idForPath = `file:${newPath}`
    const canonical = newPath !== path && panel.tabs.find((item) => item.id === idForPath)
    const replace = canonical ? canonical.id : tab.id
    const tabs = panel.tabs.flatMap<(typeof panel.tabs)[number]>((item) => {
      if (item.id === replace) return [{ ...tab, id: idForPath, path: newPath, transient: outside }]
      if (item.id === tab.id) return []
      if (item.kind !== 'file') return [item]
      if (outside && item.transient) return []
      return [item]
    })
    const activeTabId =
      panel.activeTabId !== tab.id && tabs.some((item) => item.id === panel.activeTabId) ? panel.activeTabId : idForPath
    if (newPath !== path) {
      const prior = session.files.get(newPath)
      if (prior) {
        file.wrap = prior.wrap
        file.anchor = prior.anchor
        if (tab.line === undefined) file.mode = prior.mode
      }
      session.files.delete(path)
      session.files.set(newPath, file)
      file.pending = false
      if (file.target) file.target = { ...file.target, path: newPath }
      if (this.visible?.sessionId === id && this.visible.kind === 'file' && this.visible.path === path)
        this.visible = { ...this.visible, path: newPath }
    }
    this.panels.save({ ...all, [id]: { ...panel, tabs, activeTabId } })
    this.trim()
    this.publish()
  }

  private trim() {
    const inactiveFolders: { folder: Folder; size: number }[] = []
    let entries = 0
    for (const [id, session] of this.sessions) {
      const visible = this.visible?.kind === 'files' && this.visible.sessionId === id
      for (const [path, folder] of session.folders) {
        if (folder.page && !folder.pending && !(visible && this.expandedPath(session, path))) {
          const size = Math.max(1, folder.page.entries.length)
          inactiveFolders.push({ folder, size })
          entries += size
        }
      }
    }
    if (entries > inactiveDirectoryLimit) {
      for (const { folder, size } of inactiveFolders.sort((a, b) => a.folder.used - b.folder.used)) {
        folder.page = undefined
        folder.pages = 1
        folder.stale = true
        folder.retryMore = false
        entries -= size
        if (entries <= inactiveDirectoryLimit) break
      }
    }

    this.previews.trim()
  }

  private readonly inactivePreviews = (inactive: BudgetedPreview[]) => {
    const visible = this.visible
    for (const [id, session] of this.sessions) {
      for (const [path, file] of session.files) {
        if (!file.result || (visible?.kind === 'file' && visible.sessionId === id && visible.path === path)) continue
        inactive.push(file)
      }
    }
  }
}
