import type { SessionWorkControl, WorkControlSource, WorkModes, WorkOptions } from '../app-source/work-control-source'
import type { CommandReceipt, ModelSelection, Session, Turn } from '../generated/contracts'
import type { MockClock } from './mock-clock'

type MockSessionWorkControl = Omit<SessionWorkControl, 'next' | 'queue'> & {
  next: WorkOptions
  queue: { id: string; text: string; options: WorkOptions }[]
}

export type WorkControlProfile =
  'ready' | 'steer-unavailable' | 'steer-rejected' | 'steer-uncertain' | 'settings-rejected'
type Context = {
  clock: MockClock
  id(): string
  sessions: Map<string, Session>
  unavailableReason(sessionId: string): string | undefined
  selectionReason?(sessionId: string | undefined, selection?: ModelSelection): string | undefined
  canSteer?(sessionId: string): boolean
  start(sessionId: string, text: string, options: WorkOptions): boolean
}

/** In-memory simulation; queue and steering never invoke a provider. */
export class MockWorkControl implements WorkControlSource {
  private context: Context
  private state: { draft: WorkModes; sessions: Record<string, MockSessionWorkControl> } = {
    draft: { runtimeMode: 'workspace-write', interactionMode: 'default' },
    sessions: {}
  }
  private listeners = new Set<() => void>()
  private receipts = new Map<string, CommandReceipt>()
  private generations = new Map<string, number>()
  private startedTurns = new Map<string, string>()
  private revertPauses = new Map<string, string | undefined>()
  private profile: WorkControlProfile = 'ready'
  private live = true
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
  private active(sessionId: string) {
    const turn = this.context.sessions.get(sessionId)?.turns.at(-1)
    return turn?.status === 'working' ? turn : undefined
  }
  private busy(sessionId: string) {
    const status = this.context.sessions.get(sessionId)?.turns.at(-1)?.status
    return status === 'working' || status === 'stopping'
  }
  private capability(sessionId: string) {
    return (
      !!this.active(sessionId) &&
      this.profile !== 'steer-unavailable' &&
      (this.context.canSteer?.(sessionId) ?? true) &&
      !this.context.unavailableReason(sessionId)
    )
  }
  private update(sessionId: string, value: MockSessionWorkControl) {
    const steerableTurnId =
      value.canSteer && value.steer?.status !== 'submitting' ? this.active(sessionId)?.id : undefined
    this.state = {
      ...this.state,
      sessions: { ...this.state.sessions, [sessionId]: { ...value, steerableTurnId, paused: !!value.pausedReason } }
    }
    for (const listener of this.listeners) listener()
  }
  private generation(sessionId: string) {
    const next = (this.generations.get(sessionId) ?? 0) + 1
    this.generations.set(sessionId, next)
    return next
  }
  private receipt(commandId: string, sessionId: string | null, error?: string, turnId: string | null = null) {
    const prior = this.receipts.get(commandId)
    if (prior) return prior
    const receipt: CommandReceipt = {
      commandId,
      sessionId,
      turnId,
      projectId: null,
      accepted: !error,
      error: error ?? null
    }
    this.receipts.set(commandId, receipt)
    return receipt
  }
  private existing(commandId: string) {
    return this.receipts.get(commandId)
  }
  setProfile(profile: WorkControlProfile) {
    this.profile = profile
    this.refreshCapabilities()
  }
  refreshCapabilities() {
    for (const [sessionId, state] of Object.entries(this.state.sessions))
      if (state.canSteer !== this.capability(sessionId))
        this.update(sessionId, { ...state, canSteer: this.capability(sessionId) })
  }
  started(sessionId: string) {
    const session = this.context.sessions.get(sessionId)
    const turn = session?.turns.at(-1)
    if (!turn) return
    const current = this.state.sessions[sessionId]
    const newTurn = this.startedTurns.get(sessionId) !== turn.id
    this.startedTurns.set(sessionId, turn.id)
    const runtime = turn.runtimeMode.toLowerCase()
    const next: WorkOptions = current?.next ?? {
      selection: { ...turn.modelSelection },
      runtimeMode: runtime.includes('full')
        ? 'full-access'
        : runtime.includes('read')
          ? 'read-only'
          : 'workspace-write',
      interactionMode: runtime.includes('plan') ? 'plan' : 'default'
    }
    this.update(sessionId, {
      next,
      queue: current?.queue ?? [],
      appliedGuidance: newTurn ? [] : (current?.appliedGuidance ?? []),
      paused: !!current?.pausedReason,
      pausedReason: current?.pausedReason,
      steer: newTurn ? undefined : current?.steer,
      canSteer: this.capability(sessionId)
    })
  }
  options(sessionId: string) {
    return this.state.sessions[sessionId]?.next
  }
  private validModes(modes: WorkModes) {
    return (
      ['read-only', 'workspace-write', 'full-access'].includes(modes.runtimeMode) &&
      ['default', 'plan'].includes(modes.interactionMode)
    )
  }
  async configureDraft(patch: Partial<WorkModes>, commandId: string) {
    const prior = this.existing(commandId)
    if (prior) return prior
    const draft = {
      runtimeMode: patch.runtimeMode === undefined ? this.state.draft.runtimeMode : patch.runtimeMode,
      interactionMode: patch.interactionMode === undefined ? this.state.draft.interactionMode : patch.interactionMode
    }
    const error = !this.live
      ? 'Work control is closed.'
      : this.profile === 'settings-rejected'
        ? 'Settings change was rejected.'
        : !this.validModes(draft)
          ? 'Unsupported work options.'
          : this.context.selectionReason?.(undefined)
    if (!error) {
      this.state = { ...this.state, draft }
      for (const listener of this.listeners) listener()
    }
    return this.receipt(commandId, null, error)
  }
  private selectionError(sessionId: string, selection: ModelSelection) {
    if (this.context.selectionReason) return this.context.selectionReason(sessionId, selection)
    if (
      selection.provider !== 'Codex' ||
      selection.model !== 'gpt-6-luna' ||
      !['low', 'medium', 'high'].includes(selection.effort ?? '')
    )
      return 'Unsupported work options.'
    return undefined
  }
  async configure(sessionId: string, patch: Partial<WorkOptions>, commandId: string) {
    const prior = this.existing(commandId)
    if (prior) return prior
    const current = this.state.sessions[sessionId]
    const next = current && { ...current.next, ...patch, selection: { ...(patch.selection ?? current.next.selection) } }
    const error =
      !this.live || !this.context.sessions.has(sessionId) || !current
        ? 'Session not found.'
        : this.profile === 'settings-rejected'
          ? 'Settings change was rejected.'
          : !next || !this.validModes(next)
            ? 'Unsupported work options.'
            : this.selectionError(sessionId, next.selection)
    if (!error && current && next) this.update(sessionId, { ...current, next })
    return this.receipt(commandId, sessionId, error)
  }
  async enqueue(sessionId: string, text: string, commandId: string) {
    const prior = this.existing(commandId)
    if (prior) return prior
    const current = this.state.sessions[sessionId]
    const error =
      !this.live || !this.context.sessions.has(sessionId) || !current
        ? 'Session not found.'
        : !text.trim()
          ? 'Write a message first.'
          : !this.busy(sessionId) && !current.pausedReason && !current.queue.length
            ? 'No active work to queue behind.'
            : (this.context.unavailableReason(sessionId) ?? this.selectionError(sessionId, current.next.selection))
    if (!error && current)
      this.update(sessionId, {
        ...current,
        queue: [...current.queue, { id: this.context.id(), text, options: structuredClone(current.next) }]
      })
    return this.receipt(commandId, sessionId, error)
  }
  async remove(sessionId: string, messageId: string, commandId: string) {
    const prior = this.existing(commandId)
    if (prior) return prior
    const current = this.state.sessions[sessionId]
    const error =
      !this.live || !this.context.sessions.has(sessionId) || !current
        ? 'Session not found.'
        : !current.queue.some((entry) => entry.id === messageId)
          ? 'Queued message not found.'
          : undefined
    if (!error && current) {
      const queue = current.queue.filter((entry) => entry.id !== messageId)
      this.update(sessionId, { ...current, queue, pausedReason: queue.length ? current.pausedReason : undefined })
    }
    return this.receipt(commandId, sessionId, error)
  }
  private schedule(sessionId: string) {
    const generation = this.generation(sessionId)
    this.context.clock.schedule(100, () => {
      if (!this.live || this.generations.get(sessionId) !== generation) return
      const current = this.state.sessions[sessionId]
      if (!current || current.pausedReason || !current.queue.length || this.busy(sessionId)) return
      const entry = current.queue[0]!
      const error = this.context.unavailableReason(sessionId) ?? this.selectionError(sessionId, entry.options.selection)
      if (error || !this.context.start(sessionId, entry.text, structuredClone(entry.options))) {
        const latest = this.state.sessions[sessionId]!
        this.update(sessionId, { ...latest, pausedReason: error ?? 'Queued work could not start. Resume to retry.' })
        return
      }
      const latest = this.state.sessions[sessionId]!
      this.update(sessionId, {
        ...latest,
        queue: latest.queue.filter((item) => item.id !== entry.id),
        canSteer: this.capability(sessionId)
      })
    })
  }
  async resume(sessionId: string, commandId: string) {
    const prior = this.existing(commandId)
    if (prior) return prior
    const current = this.state.sessions[sessionId]
    const error =
      !this.live || !this.context.sessions.has(sessionId) || !current
        ? 'Session not found.'
        : this.revertPauses.has(sessionId)
          ? 'Queued work is paused during simulated Revert.'
          : !current.pausedReason || !current.queue.length
            ? 'No paused queued work.'
            : this.busy(sessionId)
              ? 'Wait for active work to stop.'
              : this.context.unavailableReason(sessionId)
    if (!error && current) {
      this.update(sessionId, { ...current, pausedReason: undefined })
      this.schedule(sessionId)
    }
    return this.receipt(commandId, sessionId, error)
  }
  private submitSteer(sessionId: string, text: string, commandId: string, expectedTurnId?: string, queuedId?: string) {
    const prior = this.existing(commandId)
    if (prior) return prior
    const current = this.state.sessions[sessionId]
    const turn = this.active(sessionId)
    const error =
      !this.live || !current || !this.context.sessions.has(sessionId)
        ? 'Session not found.'
        : !text.trim()
          ? 'Write an instruction first.'
          : !turn || (expectedTurnId !== undefined && turn.id !== expectedTurnId) || !this.capability(sessionId)
            ? 'Steering is unavailable.'
            : current.steer?.status === 'submitting'
              ? 'An instruction is already submitting.'
              : undefined
    if (error || !current || !turn) return this.receipt(commandId, sessionId, error)
    const generation = this.generation(sessionId)
    this.update(sessionId, { ...current, steer: { turnId: turn.id, text, status: 'submitting' } })
    this.context.clock.schedule(400, () => {
      if (!this.live || this.generations.get(sessionId) !== generation) return
      const latest = this.state.sessions[sessionId]
      if (!latest || this.active(sessionId)?.id !== turn.id) return
      const status =
        this.profile === 'steer-rejected' ? 'rejected' : this.profile === 'steer-uncertain' ? 'uncertain' : 'applied'
      const reason =
        status === 'rejected'
          ? 'The provider rejected the instruction.'
          : status === 'uncertain'
            ? 'The instruction may not have been applied.'
            : undefined
      const queue =
        status === 'applied' && queuedId ? latest.queue.filter((entry) => entry.id !== queuedId) : latest.queue
      this.update(sessionId, {
        ...latest,
        steer: { turnId: turn.id, text, status, reason },
        appliedGuidance: status === 'applied' ? [...latest.appliedGuidance, text] : latest.appliedGuidance,
        pausedReason: !queue.length
          ? undefined
          : status === 'uncertain' && queuedId && queue.some((entry) => entry.id === queuedId)
            ? 'Queued instruction has an uncertain steering outcome. Delete it if unneeded, then resume queued work.'
            : latest.pausedReason,
        queue,
        canSteer: this.capability(sessionId)
      })
    })
    return this.receipt(commandId, sessionId, undefined, turn.id)
  }
  async steer(sessionId: string, text: string, commandId: string, expectedTurnId?: string) {
    return this.submitSteer(sessionId, text, commandId, expectedTurnId)
  }
  async steerQueued(sessionId: string, messageId: string, commandId: string, expectedTurnId?: string) {
    const prior = this.existing(commandId)
    if (prior) return prior
    const entry = this.state.sessions[sessionId]?.queue.find((item) => item.id === messageId)
    return entry
      ? this.submitSteer(sessionId, entry.text, commandId, expectedTurnId, messageId)
      : this.receipt(commandId, sessionId, 'Queued message not found.')
  }
  private fence(sessionId: string, reason: string) {
    this.generation(sessionId)
    const current = this.state.sessions[sessionId]
    if (!current) return
    const steer =
      current.steer?.status === 'submitting'
        ? { ...current.steer, status: 'uncertain' as const, reason: 'Work ended before the instruction was confirmed.' }
        : current.steer
    this.update(sessionId, {
      ...current,
      pausedReason: current.queue.length ? reason : current.pausedReason,
      steer,
      canSteer: false
    })
  }
  stopping(sessionId: string) {
    this.fence(sessionId, 'Stopped; resume queued work when ready.')
  }
  settled(sessionId: string, status: Turn['status']) {
    const current = this.state.sessions[sessionId]
    if (!current) return
    if (status !== 'completed') {
      this.fence(sessionId, 'Work ended; resume queued work when ready.')
      return
    }
    if (current.steer?.status === 'submitting')
      this.fence(sessionId, 'Work ended before the instruction was confirmed.')
    const latest = this.state.sessions[sessionId]!
    this.update(sessionId, { ...latest, canSteer: false })
    if (latest.queue.length && !latest.pausedReason) this.schedule(sessionId)
  }
  simulateRestart() {
    for (const sessionId of Object.keys(this.state.sessions))
      this.fence(sessionId, 'App restarted; resume queued work when ready.')
  }
  pauseForRevert(sessionId: string) {
    const current = this.state.sessions[sessionId]
    if (!current || this.revertPauses.has(sessionId)) return
    this.revertPauses.set(sessionId, current.pausedReason)
    this.generation(sessionId)
    if (current.queue.length) this.update(sessionId, { ...current, pausedReason: 'Paused during simulated Revert.' })
  }
  cancelRevert(sessionId: string) {
    if (!this.revertPauses.has(sessionId)) return
    const previous = this.revertPauses.get(sessionId)
    this.revertPauses.delete(sessionId)
    const current = this.state.sessions[sessionId]
    if (!current) return
    this.update(sessionId, { ...current, pausedReason: current.queue.length ? previous : undefined })
    if (this.context.sessions.has(sessionId) && current.queue.length && !previous && !this.busy(sessionId))
      this.schedule(sessionId)
  }
  pruneTurns(sessionId: string) {
    this.generation(sessionId)
    this.revertPauses.delete(sessionId)
    this.startedTurns.delete(sessionId)
    const current = this.state.sessions[sessionId]
    if (!current) return
    this.update(sessionId, {
      ...current,
      queue: [],
      pausedReason: undefined,
      steer: undefined,
      appliedGuidance: [],
      canSteer: false
    })
  }
  close() {
    this.live = false
    this.listeners.clear()
    this.generations.clear()
  }
}
