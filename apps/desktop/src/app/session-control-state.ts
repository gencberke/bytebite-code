import type {
  ApprovalRequest,
  EngineUpdate,
  ExtensionProposal,
  RestartContinuation,
  SessionControl,
  SessionSummary,
  TurnOverview
} from '../generated/contracts'
import { HistoryReadPool, historyEncodedBytes } from './history-cache-budget.ts'

type Version<T> = { value: T; sequence: number }

/** Current controls have no dependency on which historical Turns are visible. */
export class SessionControlState {
  private summary?: Version<SessionSummary>
  private latestTurn?: Version<TurnOverview | null>
  private runtime?: Version<boolean>
  private checkout?: SessionControl['checkout']
  private hasBackgroundTasks?: Version<boolean | undefined>
  private waitingForBackgroundTasks?: Version<boolean | undefined>
  private restart?: Version<RestartContinuation | undefined>
  private proposal?: Version<ExtensionProposal | undefined>
  private requests = new Map<string, Version<ApprovalRequest>>()
  private closedRequests = new Map<string, number>()
  private fence = -1
  private sequence = 0
  private generation = 0
  private closed = false
  private ready = false
  private pending?: Promise<boolean>
  private waiting?: AbortController
  private readonly epoch: string
  private readonly sessionId: string
  private readonly reads: HistoryReadPool
  private readonly changed: () => void
  private readonly invalidated: () => void

  constructor(epoch: string, sessionId: string, reads: HistoryReadPool, changed: () => void, invalidated: () => void) {
    this.epoch = epoch
    this.sessionId = sessionId
    this.reads = reads
    this.changed = changed
    this.invalidated = invalidated
  }

  read(): SessionControl | undefined {
    if (!this.ready || !this.summary || !this.latestTurn || !this.runtime) return undefined
    return {
      ...(this.restart?.value ? { restartContinuation: this.restart.value } : {}),
      ...(this.proposal?.value ? { extensionProposal: this.proposal.value } : {}),
      ...(this.checkout === undefined ? {} : { checkout: this.checkout }),
      ...(this.hasBackgroundTasks?.value === undefined ? {} : { hasBackgroundTasks: this.hasBackgroundTasks.value }),
      ...(this.waitingForBackgroundTasks?.value === undefined
        ? {}
        : { waitingForBackgroundTasks: this.waitingForBackgroundTasks.value }),
      epoch: this.epoch,
      sequence: this.sequence,
      sessionId: this.sessionId,
      summary: this.summary.value,
      latestTurn: this.latestTurn.value,
      runtimePresent: this.runtime.value,
      pendingRequests: [...this.requests.values()].map((request) => request.value)
    }
  }

  refresh(load: () => Promise<SessionControl>): Promise<boolean> {
    if (this.closed) return Promise.resolve(false)
    if (this.pending) return this.pending
    const controller = new AbortController()
    this.waiting = controller
    let release: (() => void) | undefined
    const generation = this.generation
    let readFloor = this.sequence
    const pending = this.reads
      .wait(controller.signal)
      .then((acquired) => {
        if (this.waiting === controller) this.waiting = undefined
        release = acquired
        if (!release || this.closed || generation !== this.generation) return undefined
        readFloor = this.sequence
        return load()
      })
      .then((control) => {
        if (!control || this.closed || generation !== this.generation) return false
        if (control.sequence < readFloor) throw new Error('Control read predates its invocation')
        this.install(control)
        this.changed()
        return true
      })
      .finally(() => {
        release?.()
        if (this.waiting === controller) this.waiting = undefined
        if (this.pending === pending) {
          this.pending = undefined
          this.closedRequests.clear()
        }
      })
    this.pending = pending
    return pending
  }

  adopt(control: SessionControl, notify = true) {
    if (this.closed) return
    this.install(control)
    if (notify) this.changed()
  }

  /** A branch switch this Session made reports its new checkout before the next control read. */
  adoptCheckout(checkout: NonNullable<SessionControl['checkout']>) {
    if (this.closed || !this.ready) return
    this.checkout = checkout
    this.changed()
  }

  private install(control: SessionControl) {
    if (
      control.epoch !== this.epoch ||
      control.sessionId !== this.sessionId ||
      control.summary.id !== this.sessionId ||
      (control.restartContinuation !== undefined && control.restartContinuation.sessionId !== this.sessionId) ||
      (control.latestTurn !== null && control.latestTurn.sessionId !== this.sessionId)
    )
      throw new Error('Control read has a different identity')
    if (!Number.isInteger(control.sequence) || control.sequence < 0 || control.sequence > 4294967295)
      throw new Error('Invalid control sequence')
    if (control.sequence < this.fence) return
    const nextRequests = new Map<string, Version<ApprovalRequest>>()
    for (const request of control.pendingRequests) {
      if (request.status !== 'pending' || nextRequests.has(request.id)) throw new Error('Invalid actionable Request')
      nextRequests.set(request.id, { value: request, sequence: control.sequence })
    }
    for (const [id, request] of this.requests) if (request.sequence > control.sequence) nextRequests.set(id, request)
    for (const [id, sequence] of this.closedRequests) if (sequence > control.sequence) nextRequests.delete(id)
    const latest = this.latestTurn
    if (
      latest?.value &&
      (!control.latestTurn || latest.value.position > control.latestTurn.position) &&
      latest.sequence <= control.sequence
    )
      throw new Error('Control read demoted the latest Turn')
    if (
      latest?.value &&
      control.latestTurn &&
      latest.value.position === control.latestTurn.position &&
      latest.value.id !== control.latestTurn.id
    )
      throw new Error('Control Turn position changed identity')
    if (!this.summary || this.summary.sequence <= control.sequence)
      this.summary = { value: control.summary, sequence: control.sequence }
    if (
      !latest?.value ||
      (control.latestTurn && latest.value.position < control.latestTurn.position) ||
      latest.sequence <= control.sequence
    )
      this.latestTurn = { value: control.latestTurn, sequence: control.sequence }
    if (!this.runtime || this.runtime.sequence <= control.sequence)
      this.runtime = { value: control.runtimePresent, sequence: control.sequence }
    if (!this.restart || this.restart.sequence <= control.sequence)
      this.restart = { value: control.restartContinuation, sequence: control.sequence }
    if (!this.proposal || this.proposal.sequence <= control.sequence)
      this.proposal = { value: control.extensionProposal, sequence: control.sequence }
    this.checkout = control.checkout
    if (!this.hasBackgroundTasks || this.hasBackgroundTasks.sequence <= control.sequence)
      this.hasBackgroundTasks = { value: control.hasBackgroundTasks, sequence: control.sequence }
    if (!this.waitingForBackgroundTasks || this.waitingForBackgroundTasks.sequence <= control.sequence)
      this.waitingForBackgroundTasks = { value: control.waitingForBackgroundTasks, sequence: control.sequence }
    this.requests = nextRequests
    this.fence = control.sequence
    this.sequence = Math.max(this.sequence, control.sequence)
    this.ready = true
  }

  /** The connection owns global continuity and passes the full pending Request here. */
  event(sequence: number, update: EngineUpdate) {
    if (this.closed || sequence <= this.fence) return
    if (update.kind === 'sessionChanged') {
      if (update.session.id !== this.sessionId || sequence <= (this.summary?.sequence ?? -1)) return
      this.summary = { value: update.session, sequence }
    } else {
      if (!('sessionId' in update) || update.sessionId !== this.sessionId) return
      switch (update.kind) {
        case 'sessionRemoved':
          this.close()
          return
        case 'turnChanged': {
          const latest = this.latestTurn
          if (update.turn.sessionId !== this.sessionId) throw new Error('Control Turn has a different Session')
          if (latest?.value && update.turn.position < latest.value.position) return
          if (latest?.value && update.turn.position === latest.value.position && update.turn.id !== latest.value.id)
            throw new Error('Control Turn position changed identity')
          if (latest?.value && update.turn.position === latest.value.position && sequence <= latest.sequence) return
          this.latestTurn = { value: update.turn, sequence }
          break
        }
        case 'sessionControlChanged':
          if (sequence > (this.runtime?.sequence ?? -1)) this.runtime = { value: update.runtimePresent, sequence }
          if (update.hasBackgroundTasks !== undefined && sequence > (this.hasBackgroundTasks?.sequence ?? -1))
            this.hasBackgroundTasks = { value: update.hasBackgroundTasks, sequence }
          if (
            update.waitingForBackgroundTasks !== undefined &&
            sequence > (this.waitingForBackgroundTasks?.sequence ?? -1)
          )
            this.waitingForBackgroundTasks = { value: update.waitingForBackgroundTasks, sequence }
          break
        case 'restartContinuationChanged':
          if (sequence <= (this.restart?.sequence ?? -1)) return
          if (update.continuation && update.continuation.sessionId !== this.sessionId)
            throw new Error('Restart continuation has a different Session')
          this.restart = { value: update.continuation ?? undefined, sequence }
          break
        case 'extensionProposalChanged':
          if (sequence <= (this.proposal?.sequence ?? -1)) return
          this.proposal = { value: update.proposal ?? undefined, sequence }
          break
        case 'requestChanged': {
          const id = update.history.id
          if (sequence <= Math.max(this.requests.get(id)?.sequence ?? -1, this.closedRequests.get(id) ?? -1)) return
          if (update.request) {
            if (update.request.id !== id || update.request.status !== 'pending')
              throw new Error('Invalid actionable Request')
            this.requests.set(id, { value: update.request, sequence })
            this.closedRequests.delete(id)
          } else {
            this.requests.delete(id)
            if (this.pending) this.closedRequests.set(id, sequence)
          }
          if (this.closedRequests.size > 512 || historyEncodedBytes([...this.closedRequests]) > 2 * 1024 * 1024) {
            this.close()
            this.invalidated()
            return
          }
          break
        }
        default:
          return
      }
    }
    this.sequence = Math.max(this.sequence, sequence)
    this.changed()
  }

  /** A gap retires this instance; its in-flight read keeps its slot until settlement. */
  close() {
    if (this.closed) return
    this.closed = true
    this.waiting?.abort()
    this.waiting = undefined
    this.generation++
    this.ready = false
    this.summary = undefined
    this.latestTurn = undefined
    this.runtime = undefined
    this.checkout = undefined
    this.hasBackgroundTasks = undefined
    this.waitingForBackgroundTasks = undefined
    this.restart = undefined
    this.requests.clear()
    this.closedRequests.clear()
    this.changed()
  }
}
