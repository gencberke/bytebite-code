import type { Session, Turn, CommandReceipt } from '../generated/contracts'
import type { HistoryRecovery, HistorySession, HistorySource, HistoryState } from '../app-source/history-source'
import type { MockClock } from './mock-clock'

type Context = {
  clock: MockClock
  sessions: Map<string, Session>
  startContinuation(sessionId: string, interruptedTurnId: string): boolean
  unavailableReason(sessionId: string): string | undefined
}
type Profile = 'ready' | 'older-failure' | 'continuation-unavailable' | 'continuation-failure'

/** Source-owned mock paging and restart recovery; no component owns its timers. */
export class MockHistory implements HistorySource {
  private state: HistoryState = { sessions: {}, autoContinue: false }
  private listeners = new Set<() => void>()
  private receipts = new Map<string, CommandReceipt>()
  private generations = new Map<string, number>()
  private pageGeneration = 0
  private olderReads = new Set<() => void>()
  private profile: Profile = 'ready'
  private closed = false
  private context: Context
  private stopClockReset: () => void
  constructor(context: Context) {
    this.context = context
    this.stopClockReset = context.clock.subscribeReset(() => this.cancelOlderReads())
  }

  read = () => this.state
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }
  private publish() {
    for (const listener of this.listeners) listener()
  }
  private update(sessionId: string, patch: Partial<HistorySession>) {
    const current = this.state.sessions[sessionId]
    if (!current) return
    this.state = { ...this.state, sessions: { ...this.state.sessions, [sessionId]: { ...current, ...patch } } }
    this.publish()
  }
  private fence(sessionId: string) {
    const generation = (this.generations.get(sessionId) ?? 0) + 1
    this.generations.set(sessionId, generation)
    return generation
  }
  initialize(sessionId: string) {
    if (this.closed) return
    const session = this.context.sessions.get(sessionId)
    const existing = this.state.sessions[sessionId]
    if (existing) {
      const latest = session?.turns.reduce<Turn | undefined>(
        (a, b) => (!a || b.position > a.position ? b : a),
        undefined
      )
      if (existing.recovery && latest?.id !== existing.recovery.turnId) {
        this.fence(sessionId)
        this.update(sessionId, { recovery: undefined })
      }
      return
    }
    if (!session) return
    const turns = [...session.turns].sort((a, b) => a.position - b.position)
    const firstVisiblePosition = turns[Math.max(0, turns.length - 3)]?.position ?? 0
    this.state = {
      ...this.state,
      sessions: { ...this.state.sessions, [sessionId]: { firstVisiblePosition, loading: false } }
    }
    this.publish()
  }
  setProfile(profile: Profile) {
    if (!this.closed) this.profile = profile
  }
  select(sessionId?: string) {
    if (this.closed) return
    this.cancelOlderReads()
    this.pageGeneration++
    for (const [id, state] of Object.entries(this.state.sessions)) {
      if (state.loading) this.update(id, { loading: false })
    }
    if (!sessionId) return
    this.initialize(sessionId)
    const turns = [...(this.context.sessions.get(sessionId)?.turns ?? [])].sort((a, b) => a.position - b.position)
    this.update(sessionId, {
      firstVisiblePosition: turns[Math.max(0, turns.length - 3)]?.position ?? 0,
      loading: false,
      error: undefined
    })
  }
  private cancelOlderReads() {
    for (const cancel of this.olderReads) cancel()
    this.olderReads.clear()
  }
  /** The shared reader owns cursors and rows; this only simulates transport delay/failure. */
  readOlder(sessionId: string): Promise<void> {
    if (this.closed) return Promise.reject(new Error('History source is closed.'))
    return new Promise((resolve, reject) => {
      let settled = false
      const finish = (error?: string) => {
        if (settled) return
        settled = true
        this.olderReads.delete(cancel)
        if (error) reject(new Error(error))
        else resolve()
      }
      const cancel = () => finish('History read was interrupted.')
      this.olderReads.add(cancel)
      this.context.clock.schedule(500, () => {
        if (!this.context.sessions.has(sessionId)) finish('Session not found.')
        else if (this.profile === 'older-failure') finish('Could not load older messages. Try again.')
        else finish()
      })
    })
  }
  loadOlder = (sessionId: string) => {
    if (this.closed) return
    this.initialize(sessionId)
    const current = this.state.sessions[sessionId]
    const session = this.context.sessions.get(sessionId)
    if (
      !current ||
      !session ||
      current.loading ||
      !session.turns.some((t) => t.position < current.firstVisiblePosition)
    )
      return
    const boundary = current.firstVisiblePosition
    const generation = this.pageGeneration
    this.update(sessionId, { loading: true, error: undefined })
    this.context.clock.schedule(500, () => {
      const state = this.state.sessions[sessionId]
      const latest = this.context.sessions.get(sessionId)
      if (
        this.closed ||
        generation !== this.pageGeneration ||
        !state?.loading ||
        state.firstVisiblePosition !== boundary ||
        !latest
      )
        return
      if (this.profile === 'older-failure') {
        this.update(sessionId, { loading: false, error: 'Could not load older messages. Try again.' })
        return
      }
      const older = latest.turns.filter((t) => t.position < boundary).sort((a, b) => b.position - a.position)[0]
      this.update(sessionId, { loading: false, firstVisiblePosition: older?.position ?? boundary })
    })
  }
  restartInterrupted(sessionId: string, turnId: string, reason: string, eligible: boolean) {
    if (this.closed) return
    this.initialize(sessionId)
    if (!this.state.sessions[sessionId]) return
    this.fence(sessionId)
    this.update(sessionId, { recovery: { turnId, reason, canContinue: eligible } })
    if (eligible && this.state.autoContinue) this.schedule(sessionId)
  }
  setAutoContinue(enabled: boolean) {
    if (this.closed || enabled === this.state.autoContinue) return
    this.state = { ...this.state, autoContinue: enabled }
    this.publish()
    for (const [sessionId, session] of Object.entries(this.state.sessions)) {
      if (!session.recovery) continue
      if (enabled && session.recovery.canContinue) this.schedule(sessionId)
      else if (!enabled && session.recovery.autoContinueAt !== undefined) {
        this.fence(sessionId)
        this.update(sessionId, { recovery: { ...session.recovery, autoContinueAt: undefined } })
      }
    }
  }
  private schedule(sessionId: string) {
    const recovery = this.state.sessions[sessionId]?.recovery
    if (!recovery?.canContinue || recovery.autoContinueAt !== undefined) return
    const generation = this.fence(sessionId)
    this.update(sessionId, { recovery: { ...recovery, autoContinueAt: this.context.clock.now() + 10000 } })
    this.context.clock.schedule(10000, () => {
      if (this.generations.get(sessionId) !== generation) return
      this.dispatch(sessionId)
    })
  }
  private dispatch(sessionId: string): string | undefined {
    const recovery = this.state.sessions[sessionId]?.recovery
    if (this.closed || !recovery?.canContinue) return 'Continuation is no longer available.'
    this.fence(sessionId)
    const session = this.context.sessions.get(sessionId)
    const latest = session?.turns.reduce<Turn | undefined>((a, b) => (!a || b.position > a.position ? b : a), undefined)
    const error =
      !latest || latest.id !== recovery.turnId || latest.status !== 'interrupted'
        ? 'The interrupted Turn is no longer the latest Turn.'
        : this.profile === 'continuation-unavailable'
          ? 'Provider is unavailable; saved history remains readable.'
          : this.context.unavailableReason(sessionId)
    if (error) {
      this.update(sessionId, { recovery: { ...recovery, reason: error, autoContinueAt: undefined } })
      return error
    }
    // Fence and remove recovery before invoking the world, including synchronous notifications.
    this.update(sessionId, { recovery: undefined })
    if (this.profile === 'continuation-failure' || !this.context.startContinuation(sessionId, recovery.turnId)) {
      const reason = 'Could not continue the interrupted Turn. Try again.'
      this.update(sessionId, { recovery: { ...recovery, reason, autoContinueAt: undefined } })
      return reason
    }
  }
  private receipt(sessionId: string, commandId: string, error?: string, recovery?: HistoryRecovery): CommandReceipt {
    const result: CommandReceipt = {
      commandId,
      accepted: !error,
      sessionId,
      turnId: recovery?.turnId ?? null,
      projectId: null,
      error: error ?? null
    }
    this.receipts.set(commandId, result)
    return result
  }
  continue = async (sessionId: string, commandId: string): Promise<CommandReceipt> => {
    if (this.closed) return this.receipt(sessionId, commandId, 'History source is closed.')
    const prior = this.receipts.get(commandId)
    if (prior) return prior
    const recovery = this.state.sessions[sessionId]?.recovery
    const error = this.dispatch(sessionId)
    return this.receipt(sessionId, commandId, error, recovery)
  }
  cancelContinuation = async (sessionId: string, commandId: string): Promise<CommandReceipt> => {
    if (this.closed) return this.receipt(sessionId, commandId, 'History source is closed.')
    const prior = this.receipts.get(commandId)
    if (prior) return prior
    const recovery = this.state.sessions[sessionId]?.recovery
    if (this.closed || !recovery || recovery.autoContinueAt === undefined)
      return this.receipt(sessionId, commandId, 'No scheduled continuation to cancel.', recovery)
    this.fence(sessionId)
    this.update(sessionId, { recovery: { ...recovery, autoContinueAt: undefined } })
    return this.receipt(sessionId, commandId, undefined, recovery)
  }
  pruneTurns(sessionId: string, removed: Set<string>) {
    const current = this.state.sessions[sessionId]
    if (!current) return
    this.fence(sessionId)
    const last = this.context.sessions.get(sessionId)?.turns.at(-1)?.position ?? 0
    this.update(sessionId, {
      loading: false,
      error: undefined,
      firstVisiblePosition: Math.min(current.firstVisiblePosition, last),
      ...(current.recovery && removed.has(current.recovery.turnId) ? { recovery: undefined } : {})
    })
  }
  close() {
    this.closed = true
    this.cancelOlderReads()
    this.stopClockReset()
    for (const sessionId of Object.keys(this.state.sessions)) this.fence(sessionId)
    this.listeners.clear()
  }
}
