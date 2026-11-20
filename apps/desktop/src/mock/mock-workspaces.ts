import type {
  MockWorkspaceSource,
  MockWorkspaceState,
  WorkspaceChoice,
  WorkspaceMove
} from '../app-source/workspace-source'
import type { TitleModelSelection } from '../app-source/settings-source'
import type { Project, Session } from '../generated/contracts'
import type { MockClock } from './mock-clock'
import type { ChangeFile } from '../app-source/changes-source'

export type WorkspaceProfile =
  'ready' | 'missing-folder' | 'move-failure' | 'title-unavailable' | 'continuation-unsupported'
type Context = {
  clock: MockClock
  id(): string
  sessions: Map<string, Session>
  projects: Map<string, Project>
  titleSelection?(): TitleModelSelection | undefined
  titleUnavailableReason?(selection: TitleModelSelection): string | undefined
  changed(sessionIds: string[], projectIds?: string[]): void
}

/** Isolated simulation: paths and files never reach the host filesystem. */
export class MockWorkspaces implements MockWorkspaceSource {
  readonly managedWorkspace = '/mock/workspaces/new-session'
  private state: MockWorkspaceState = { titles: {} }
  private listeners = new Set<() => void>()
  private files = new Map<string, Map<string, string>>([
    ['/mock/ledger-api', new Map([['README.md', 'Ledger README']])]
  ])
  private turnBaselines = new Map<
    string,
    { sessionId: string; workspace: string; version: number; files: Map<string, string> }
  >()
  private workspaceVersions = new Map<string, number>()
  private workspaceWrites: { workspace: string; sessionId: string; version: number }[] = []
  private titleVersions = new Map<string, number>()
  private generation = 0
  private live = true
  private profile: WorkspaceProfile = 'ready'
  private context: Context
  constructor(context: Context) {
    this.context = context
  }
  read = () => this.state
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  private notify() {
    for (const listener of this.listeners) listener()
  }
  private move(move?: WorkspaceMove, projectIds?: string[]) {
    const previous = this.state.move
    this.state = { ...this.state, move }
    if (previous?.phase === 'moving' || move?.phase === 'moving') {
      const sessionId = move?.sessionId ?? previous?.sessionId
      if (sessionId) this.context.changed([sessionId], projectIds)
    }
    this.notify()
  }
  setProfile(profile: WorkspaceProfile) {
    this.profile = profile
    this.context.changed([...this.context.sessions.keys()])
    this.notify()
  }
  workspaceUnavailableReason(workspace: string): string | undefined {
    if (this.profile === 'missing-folder' && workspace !== this.managedWorkspace)
      return 'Workspace folder is missing; saved history remains available.'
    const move = this.state.move
    if (move?.phase === 'moving' && (workspace === move.source || workspace === move.destination))
      return 'Workspace move is in progress.'
    return undefined
  }
  unavailableReason(sessionId: string): string | undefined {
    const session = this.context.sessions.get(sessionId)
    return session ? this.workspaceUnavailableReason(session.workspace) : undefined
  }
  managedPath() {
    return `/mock/workspaces/${this.context.id()}`
  }
  private ensureFiles(workspace: string) {
    if (!this.files.has(workspace))
      this.files.set(
        workspace,
        new Map([
          ['README.md', 'Session README'],
          ['notes.txt', 'Session notes']
        ])
      )
    return this.files.get(workspace)!
  }
  captureTurn(sessionId: string, turnId: string) {
    const session = this.context.sessions.get(sessionId)
    if (!session) return
    this.turnBaselines.set(turnId, {
      sessionId,
      workspace: session.workspace,
      version: this.workspaceVersion(session.workspace),
      files: new Map(this.ensureFiles(session.workspace))
    })
  }
  workspaceVersion(workspace: string) {
    return this.workspaceVersions.get(workspace) ?? 0
  }
  private wrote(workspace: string, sessionId: string) {
    const version = this.workspaceVersion(workspace) + 1
    this.workspaceVersions.set(workspace, version)
    this.workspaceWrites.push({ workspace, sessionId, version })
  }
  recordTurn(sessionId: string, turnId: string, files: ChangeFile[]) {
    const session = this.context.sessions.get(sessionId)
    const baseline = this.turnBaselines.get(turnId)
    if (!session || baseline?.workspace !== session.workspace) return
    const workspace = this.ensureFiles(session.workspace)
    for (const file of files) {
      if (file.previousPath) workspace.delete(file.previousPath)
      if (file.change === 'deleted') workspace.delete(file.path)
      else
        workspace.set(
          file.path,
          `Simulated ${turnId}: ${file.hunks
            .flat()
            .map((line) => line.text)
            .join('\n')}`
        )
    }
    if (files.length) this.wrote(session.workspace, sessionId)
  }
  canRestore(sessionId: string, turnId: string) {
    const baseline = this.turnBaselines.get(turnId)
    return (
      !!baseline &&
      baseline.sessionId === sessionId &&
      baseline.workspace === this.context.sessions.get(sessionId)?.workspace &&
      !this.workspaceWrites.some(
        (entry) =>
          entry.workspace === baseline.workspace && entry.sessionId !== sessionId && entry.version > baseline.version
      )
    )
  }
  restorePaths(sessionId: string, turnId: string) {
    const session = this.context.sessions.get(sessionId)
    const baseline = this.turnBaselines.get(turnId)
    if (!session || !baseline || baseline.workspace !== session.workspace) return []
    const current = this.files.get(session.workspace) ?? new Map<string, string>()
    return [...new Set([...current.keys(), ...baseline.files.keys()])].filter(
      (path) => current.get(path) !== baseline.files.get(path)
    )
  }
  restoreTurn(sessionId: string, turnId: string, removed: Set<string>) {
    const session = this.context.sessions.get(sessionId)
    const baseline = this.turnBaselines.get(turnId)
    if (!session || !baseline || baseline.workspace !== session.workspace) return
    this.files.set(session.workspace, new Map(baseline.files))
    for (const [id, other] of this.turnBaselines)
      if (
        removed.has(id) ||
        (other.workspace === session.workspace && other.sessionId !== sessionId && other.version >= baseline.version)
      )
        this.turnBaselines.delete(id)
    this.wrote(session.workspace, sessionId)
  }
  started(sessionId: string, titleSelection?: TitleModelSelection, generateTitle = true) {
    const session = this.context.sessions.get(sessionId)
    if (!session) return
    this.ensureFiles(session.workspace)
    if (!generateTitle) return
    const selection = titleSelection ?? this.context.titleSelection?.()
    if (!selection && this.context.titleSelection) return
    const version = (this.titleVersions.get(sessionId) ?? 0) + 1
    this.titleVersions.set(sessionId, version)
    const titleInput = session.title
    const unavailableAtStart = selection && this.context.titleUnavailableReason?.(selection)
    this.state = { ...this.state, titles: { ...this.state.titles, [sessionId]: 'pending' } }
    this.notify()
    this.context.clock.schedule(1200, () => {
      if (!this.live || this.titleVersions.get(sessionId) !== version) return
      const current = this.context.sessions.get(sessionId)
      if (!current) return
      const unavailable =
        this.profile === 'title-unavailable' ||
        !!unavailableAtStart ||
        !!(selection && this.context.titleUnavailableReason?.(selection))
      if (!unavailable) {
        const subject = titleInput.trim().split(/\s+/).slice(0, 5).join(' ').slice(0, 48)
        current.title = subject ? `Working on ${subject}` : 'New Session'
      }
      this.state = {
        ...this.state,
        titles: { ...this.state.titles, [sessionId]: unavailable ? 'fallback' : 'generated' }
      }
      if (!unavailable) this.context.changed([sessionId])
      this.notify()
    })
  }
  manuallyRenamed(sessionId: string) {
    this.titleVersions.set(sessionId, (this.titleVersions.get(sessionId) ?? 0) + 1)
    const titles = { ...this.state.titles }
    delete titles[sessionId]
    this.state = { ...this.state, titles }
    this.notify()
  }
  private busy(path: string) {
    return [...this.context.sessions.values()].some(
      (session) =>
        session.workspace === path &&
        session.turns.some((turn) => turn.status === 'working' || turn.status === 'stopping')
    )
  }
  private reason(move: WorkspaceMove): string | undefined {
    const session = this.context.sessions.get(move.sessionId)
    if (!session || session.workspace !== move.source || session.projectId !== null)
      return 'Source Session or workspace changed.'
    if (this.profile === 'missing-folder' || !this.files.has(move.source)) return 'Workspace folder is missing.'
    if (this.profile === 'continuation-unsupported') return 'Provider continuation at the destination is unavailable.'
    if (
      [...this.context.sessions.values()].some(
        (other) => other.id !== move.sessionId && other.workspace === move.source
      )
    )
      return 'Other sessions use this workspace. Move is available only for a dedicated session workspace.'
    if (this.busy(move.source)) return 'Stop active work before moving this Session.'
    if (this.busy(move.destination)) return 'Destination workspace has active work.'
    if (move.destination === move.source) return 'Source and destination are the same.'
    if (move.projectId) {
      if (this.context.projects.get(move.projectId)?.root !== move.destination)
        return 'Destination Project changed or was removed.'
    } else if ([...this.context.projects.values()].some((project) => project.root === move.destination))
      return 'A Project already uses this destination.'
    return undefined
  }
  async preview(sessionId: string, target: { projectId: string } | { name: string }) {
    if (this.state.move?.phase === 'moving') return
    const session = this.context.sessions.get(sessionId)
    if (!session) return
    const project = 'projectId' in target ? this.context.projects.get(target.projectId) : undefined
    const name = 'name' in target ? target.name.trim() : undefined
    const destination = project?.root ?? (name ? `/mock/projects/${name.toLowerCase().replace(/\s+/g, '-')}` : '')
    const sourceFiles = this.files.get(session.workspace) ?? new Map<string, string>()
    const destFiles = this.files.get(destination) ?? new Map<string, string>()
    const move: WorkspaceMove = {
      sessionId,
      title: session.title,
      source: session.workspace,
      destination,
      ...('projectId' in target ? { projectId: target.projectId } : { newProjectName: name }),
      phase: 'preview',
      files: [...sourceFiles.keys()].map((path) => ({ path, conflict: destFiles.has(path) }))
    }
    move.blockedReason =
      'projectId' in target && !project
        ? 'Destination Project not found.'
        : name !== undefined && (!name || !/^[\p{L}\p{N}][\p{L}\p{N} _-]*$/u.test(name))
          ? 'Enter a valid Project name.'
          : this.reason(move)
    this.move(move)
  }
  resolve(path: string, choice: WorkspaceChoice) {
    const move = this.state.move
    if (!move || (move.phase !== 'preview' && move.phase !== 'failed')) return
    this.move({
      ...move,
      files: move.files.map((file) => (file.path === path && file.conflict ? { ...file, choice } : file))
    })
  }
  async confirm() {
    const move = this.state.move
    if (!move || (move.phase !== 'preview' && move.phase !== 'failed')) return
    const reason =
      this.reason(move) ??
      (move.files.some((file) => file.conflict && !file.choice) ? 'Choose how to resolve each conflict.' : undefined)
    if (reason || (move.blockedReason && move.blockedReason === 'Enter a valid Project name.')) {
      this.move({ ...move, blockedReason: reason ?? move.blockedReason })
      return
    }
    const generation = ++this.generation
    this.move({ ...move, phase: 'moving', blockedReason: undefined, error: undefined })
    this.context.clock.schedule(800, () => {
      if (!this.live || generation !== this.generation) return
      const current = this.state.move
      if (!current || current.phase !== 'moving') return
      const error =
        this.reason(current) ??
        (this.profile === 'move-failure' ? 'Move failed; no files or Session details changed.' : undefined)
      if (error) {
        this.move({ ...current, phase: 'failed', error })
        return
      }
      const source = this.files.get(current.source) ?? new Map<string, string>()
      const destination = new Map(this.files.get(current.destination) ?? [])
      for (const [path, contents] of source) {
        const file = current.files.find((entry) => entry.path === path)
        if (!destination.has(path) || file?.choice === 'use-session') destination.set(path, contents)
      }
      let projectId = current.projectId
      if (!projectId) {
        projectId = this.context.id()
        this.context.projects.set(projectId, {
          id: projectId,
          name: current.newProjectName!,
          root: current.destination,
          pinned: false,
          position: this.context.projects.size
        })
      }
      this.files.set(current.destination, destination)
      this.files.delete(current.source)
      const session = this.context.sessions.get(current.sessionId)!
      session.workspace = current.destination
      session.projectId = projectId
      this.move({ ...current, projectId, phase: 'moved' }, [projectId])
    })
  }
  dismiss() {
    if (this.state.move?.phase === 'moving') return
    this.generation++
    this.move(undefined)
  }
  close() {
    this.live = false
    this.generation++
    this.listeners.clear()
  }
}
