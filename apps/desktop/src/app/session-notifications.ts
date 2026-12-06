import type { NotificationHost, NotificationKind, NotificationPreferences } from '../app-source/notifications-source'
import type { EngineEvent, SessionSummary, Snapshot, TurnOverview, TurnStatus } from '../generated/contracts'

/** A fixed title per kind; the body is the Session title, never prompt text or tool input. */
export const notificationTitles: Record<NotificationKind, string> = {
  completion: 'Session completed',
  failure: 'Session failed',
  usageLimit: 'Usage limit reached',
  approval: 'Approval needed',
  question: 'Input needed'
}

const category = (kind: NotificationKind): 'workCompletes' | 'inputNeeded' =>
  kind === 'approval' || kind === 'question' ? 'inputNeeded' : 'workCompletes'

type LatestTurn = { id: string; position: number; status: TurnStatus; settledAtMs: number | null; stopping: boolean }

/** What one Session's notifications depend on, and what already notified. */
type Observed = {
  title: string
  status: TurnStatus
  /** A completed Turn leaves the Session idle unless a queued message starts the next one. */
  idleAfterCompletion: boolean
  turn?: LatestTurn
  /**
   * The settle time of the newest Turn already notified or deliberately skipped. The first
   * observation counts every Turn settled before it as handled.
   */
  completionMark: number
  /** The Requests of the latest Turn that already notified. */
  handled: Set<string>
}

function observed(summary: SessionSummary, prior: Observed | undefined, nowMs: number): Observed {
  return {
    title: summary.title,
    status: summary.latestTurnStatus,
    idleAfterCompletion: summary.queue.entries.length === 0 || summary.queue.paused,
    turn: prior?.turn,
    completionMark: prior?.completionMark ?? nowMs,
    handled: prior?.handled ?? new Set()
  }
}

/**
 * Turns committed Session changes into native notifications (notifications spec, after T3 Code's
 * notification gate). It reads the snapshot and event stream the window already reads, which keeps
 * flowing while the window is hidden or closed under the continue policy. Every attention key is
 * handled once whether or not anything is shown, so an event in the foreground, with a category off
 * or without permission is never replayed later; the host shows nothing while the app is in front.
 */
export class SessionNotifications {
  private sessions = new Map<string, Observed>()
  /** Between a lost connection and its next snapshot nothing is observed. */
  private observing = false
  private readonly host: NotificationHost
  private readonly preferences: () => NotificationPreferences
  private readonly now: () => number

  constructor(host: NotificationHost, preferences: () => NotificationPreferences, now: () => number = Date.now) {
    this.host = host
    this.preferences = preferences
    this.now = now
  }

  /** The first observation after startup or a reconnect: it never notifies. */
  connected(snapshot: Snapshot) {
    const now = this.now()
    this.sessions = new Map(snapshot.sessions.map((summary) => [summary.id, observed(summary, undefined, now)]))
    this.observing = true
  }

  /** The connection lost events; the next snapshot starts a fresh observation. */
  resync() {
    this.sessions.clear()
    this.observing = false
  }

  event({ update }: EngineEvent) {
    if (!this.observing) return
    switch (update.kind) {
      case 'sessionChanged': {
        const prior = this.sessions.get(update.session.id)
        const next = observed(update.session, prior, this.now())
        this.sessions.set(update.session.id, next)
        // A Session seen for the first time only starts its observation.
        if (prior) this.settle(update.session.id, next)
        return
      }
      case 'turnChanged': {
        const session = this.sessions.get(update.sessionId)
        if (session && this.adopt(session, update.turn)) this.settle(update.sessionId, session)
        return
      }
      case 'requestChanged': {
        const session = this.sessions.get(update.sessionId)
        const request = update.request
        if (!session || !request || request.status !== 'pending' || request.responseSubmitted) return
        this.notify(update.sessionId, session, `request:${request.id}`, request.question ? 'question' : 'approval')
        return
      }
      case 'sessionArchived':
      case 'sessionRemoved':
        // An archived or deleted Session never notifies, and its shown notification goes.
        if (this.sessions.delete(update.sessionId)) void this.host.remove(update.sessionId).catch(() => {})
        return
    }
  }

  /** Follows the Session's latest Turn; an older Turn's late update changes nothing. */
  private adopt(session: Observed, turn: TurnOverview): boolean {
    const current = session.turn
    if (current && turn.position < current.position) return false
    const same = current?.id === turn.id
    if (!same) session.handled.clear()
    session.turn = {
      id: turn.id,
      position: turn.position,
      status: turn.status,
      settledAtMs: turn.settledAtMs,
      // A Turn the user stopped never notifies completion, even when the provider completes it first.
      stopping: turn.status === 'stopping' || (same && current?.stopping === true)
    }
    return true
  }

  /**
   * The Session and its latest Turn agree on how the Turn settled. A completed Turn notifies once
   * the Session is idle; a failed one notifies failure, never completion; a stopped one notifies
   * nothing. Each settled Turn is handled once, by its settle time.
   */
  private settle(sessionId: string, session: Observed) {
    const turn = session.turn
    if (!turn || turn.status !== session.status || turn.settledAtMs === null) return
    if (turn.settledAtMs <= session.completionMark) return
    if (turn.status === 'completed' && !session.idleAfterCompletion) return
    session.completionMark = turn.settledAtMs
    // Usage limit is a distinct cause of failure that the engine does not report yet (GEN-72).
    if (turn.status === 'failed') this.deliver(sessionId, session, 'failure')
    else if (turn.status === 'completed' && !turn.stopping) this.deliver(sessionId, session, 'completion')
  }

  private notify(sessionId: string, session: Observed, key: string, kind: NotificationKind) {
    if (session.handled.has(key)) return
    session.handled.add(key)
    this.deliver(sessionId, session, kind)
  }

  private deliver(sessionId: string, session: Observed, kind: NotificationKind) {
    const preferences = this.preferences()
    if (!preferences.enabled || !preferences[category(kind)]) return
    // A failed delivery changes nothing else; the Session keeps its state.
    void this.host.deliver({ sessionId, kind, title: notificationTitles[kind], body: session.title }).catch(() => {})
  }
}
