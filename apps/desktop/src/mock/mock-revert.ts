import type { RevertOperation, RevertSource, RevertState } from '../app-source/revert-source'
import type { Session } from '../generated/contracts'
import type { MockClock } from './mock-clock'
import type { MockChanges } from './mock-changes'
import type { MockWorkControl } from './mock-work-control'
import type { MockWorkspaces } from './mock-workspaces'

export type RevertProfile = 'provider-default' | 'supported' | 'unsupported'
type Context = {
  clock: MockClock
  sessions: Map<string, Session>
  changes: MockChanges
  workControl: MockWorkControl
  workspaces: MockWorkspaces
  selected(): string | undefined
  unavailableReason(session: Session): string | undefined
  restore(sessionId: string, turnId: string): void
}

/** A breadth-only simulation. It never calls a provider or touches the filesystem. */
export class MockRevert implements RevertSource {
  private state: RevertState = {}
  private listeners = new Set<() => void>()
  private profile: RevertProfile = 'provider-default'
  private generation = 0
  private fingerprint?: string
  private live = true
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
  private update(operation?: RevertOperation) {
    this.state = { operation }
    for (const listener of this.listeners) listener()
  }
  setProfile(profile: RevertProfile) {
    this.profile = profile
  }
  profileFor() {
    return this.profile
  }
  private signature(session: Session) {
    return JSON.stringify({
      workspace: session.workspace,
      workspaceVersion: this.context.workspaces.workspaceVersion(session.workspace),
      sessions: [...this.context.sessions.values()]
        .filter((other) => other.workspace === session.workspace)
        .map((other) => [other.id, other.turns.map((turn) => [turn.id, turn.status])]),
      changes: this.context.changes.read().sessions[session.id],
      queue: this.context.workControl.read().sessions[session.id]?.queue ?? []
    })
  }
  private reason(sessionId: string, turnId: string): string | undefined {
    const session = this.context.sessions.get(sessionId)
    const turn = session?.turns.find((entry) => entry.id === turnId)
    const capture = this.context.changes.read().sessions[sessionId]?.turns.find((entry) => entry.turnId === turnId)
    if (!session || !turn) return 'The selected Turn is no longer available.'
    if (this.context.selected() !== sessionId) return 'Select this Session before reverting.'
    const unavailableReason = this.context.unavailableReason(session)
    if (unavailableReason) return unavailableReason
    if (this.profile === 'unsupported' || (this.profile === 'provider-default' && session.provider !== 'Codex'))
      return 'Simulated conversation rollback is unavailable for this provider.'
    if (turn.status === 'working' || turn.status === 'stopping' || capture?.status !== 'ready')
      return 'Only a settled, tracked Turn can be reverted.'
    if (
      [...this.context.sessions.values()].some(
        (other) =>
          other.workspace === session.workspace &&
          other.turns.some((entry) => entry.status === 'working' || entry.status === 'stopping')
      )
    )
      return 'Stop all work in this workspace before reverting.'
    if (
      this.context.changes
        .read()
        .sessions[sessionId]?.turns.some((entry) => entry.position >= turn.position && entry.status !== 'ready')
    )
      return 'A later simulated workspace capture is unavailable.'
    if (!this.context.workspaces.canRestore(sessionId, turnId))
      return 'The simulated workspace baseline is unavailable.'
    return undefined
  }
  preview = (sessionId: string, turnId: string) => {
    if (!this.live) return
    if (this.state.operation?.phase === 'backing-up' || this.state.operation?.phase === 'restoring') return
    this.generation++
    const session = this.context.sessions.get(sessionId)
    const turn = session?.turns.find((entry) => entry.id === turnId)
    const captures = this.context.changes.read().sessions[sessionId]?.turns ?? []
    const position = turn?.position ?? -1
    const reason = this.reason(sessionId, turnId)
    const affectedPaths = [
      ...new Set([
        ...this.context.workspaces.restorePaths(sessionId, turnId),
        ...(turn
          ? captures
              .filter((entry) => entry.position >= position)
              .flatMap((entry) => entry.files.map((file) => file.path))
          : [])
      ])
    ].sort()
    const operation: RevertOperation = {
      phase: reason ? 'unavailable' : 'inspect',
      sessionId,
      turnId,
      position,
      affectedPaths,
      laterTurnCount: session?.turns.filter((entry) => entry.position > position).length ?? 0,
      queuedWorkCount: this.context.workControl.read().sessions[sessionId]?.queue.length ?? 0,
      mockBackupDestination: `/mock/revert-backups/${sessionId}/${turnId}`,
      notice: 'Simulation only: no provider, real files, or backup are changed.',
      ...(reason ? { reason } : {})
    }
    this.fingerprint = session ? this.signature(session) : undefined
    this.update(operation)
  }
  cancel = () => {
    if (!this.live) return
    this.generation++
    if (this.state.operation) this.context.workControl.cancelRevert(this.state.operation.sessionId)
    this.fingerprint = undefined
    this.update()
  }
  dismiss = () => this.cancel()
  private revalidate(operation: RevertOperation) {
    const session = this.context.sessions.get(operation.sessionId)
    return (
      this.reason(operation.sessionId, operation.turnId) ??
      (!session || this.signature(session) !== this.fingerprint
        ? 'The workspace or work changed. Inspect the Turn again.'
        : undefined)
    )
  }
  confirm = () => {
    const operation = this.state.operation
    if (!this.live || operation?.phase !== 'inspect') return
    const reason = this.revalidate(operation)
    if (reason) {
      this.update({ ...operation, phase: 'unavailable', reason })
      return
    }
    const generation = ++this.generation
    this.context.workControl.pauseForRevert(operation.sessionId)
    if (!this.live || generation !== this.generation) return
    this.update({ ...operation, phase: 'backing-up' })
    this.context.clock.schedule(500, () => {
      if (!this.live || this.generation !== generation) return
      const error = this.revalidate(operation)
      if (error) {
        this.context.workControl.cancelRevert(operation.sessionId)
        if (!this.live || this.generation !== generation) return
        this.update({ ...operation, phase: 'unavailable', reason: error })
        return
      }
      this.update({ ...operation, phase: 'restoring' })
      this.context.clock.schedule(500, () => {
        if (!this.live || this.generation !== generation) return
        const error = this.revalidate(operation)
        if (error) {
          this.context.workControl.cancelRevert(operation.sessionId)
          if (!this.live || this.generation !== generation) return
          this.update({ ...operation, phase: 'unavailable', reason: error })
          return
        }
        this.context.restore(operation.sessionId, operation.turnId)
        if (!this.live || this.generation !== generation) return
        this.update({ ...operation, phase: 'success' })
      })
    })
  }
  navigationChanged(selected?: string) {
    if (this.state.operation && this.state.operation.sessionId !== selected) this.cancel()
  }
  busyWorkspace(workspace: string) {
    const operation = this.state.operation
    return (
      !!operation &&
      (operation.phase === 'backing-up' || operation.phase === 'restoring') &&
      this.context.sessions.get(operation.sessionId)?.workspace === workspace
    )
  }
  close() {
    if (this.state.operation) this.context.workControl.cancelRevert(this.state.operation.sessionId)
    this.live = false
    this.generation++
    this.listeners.clear()
  }
}
