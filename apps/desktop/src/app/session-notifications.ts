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

type LatestTurn = {
  id: string
  position: number
  status: TurnStatus
  settledAtMs: number | null
  stopping: boolean
  limited: boolean
  /** The user's own message started it; an agent's message, such as a task's brief, names its sender. */
  userStarted: boolean
  /** The Session whose agent's message started it. */
  sender?: string
  /** The app's own compaction, which notifies only when it fails (GEN-73). */
  quiet: boolean
}

const settled = (status: TurnStatus) => status !== 'working' && status !== 'stopping'

/** What one Session's notifications depend on, and what already notified. */
type Observed = {
  title: string
  /** The Session that delegated this one, whose chat shows it (session delegation spec). */
  parentSessionId?: string
  status: TurnStatus
  /** A completed Turn leaves the Session idle unless a queued message starts the next one. */
  idleAfterCompletion: boolean
  turn?: LatestTurn
  /**
   * Settlements up to this engine time came before the observation began. A Session settled in
   * the connection's snapshot sets it to its last activity, which its latest settlement is part
   * of; an active Session, or one seen first in an event, has none.
   */
  baseline: number
  /** The latest settlement already notified or deliberately skipped: the Turn and when it settled. */
  handledSettlement?: string
  /** The Session reported stopping before its Turn was seen, as after a reconnect. */
  stoppingUnseenTurn: boolean
  /** The Requests of the latest Turn that already notified. */
  handled: Set<string>
}

function observed(summary: SessionSummary, prior: Observed | undefined, baseline: number): Observed {
  const next: Observed = {
    title: summary.title,
    parentSessionId: summary.delegatedBy?.parentSessionId,
    status: summary.latestTurnStatus,
    idleAfterCompletion: summary.queue.entries.length === 0 || summary.queue.paused,
    turn: prior?.turn,
    baseline: prior?.baseline ?? baseline,
    handledSettlement: prior?.handledSettlement,
    stoppingUnseenTurn: prior?.stoppingUnseenTurn ?? false,
    handled: prior?.handled ?? new Set()
  }
  if (summary.latestTurnStatus === 'stopping') {
    // A Turn the user stopped never notifies completion, even when the provider completes it first.
    if (next.turn && next.turn.settledAtMs === null) next.turn.stopping = true
    else next.stoppingUnseenTurn = true
  }
  return next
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

  constructor(host: NotificationHost, preferences: () => NotificationPreferences) {
    this.host = host
    this.preferences = preferences
  }

  /**
   * The first observation after startup or a reconnect: it never notifies, and a settlement it
   * already contains never notifies later. Judged by the snapshot's own state, not by when it
   * arrived, so changes committed after it and delivered with it still notify.
   */
  connected(snapshot: Snapshot) {
    this.sessions = new Map(
      snapshot.sessions.map((summary) => [
        summary.id,
        observed(summary, undefined, settled(summary.latestTurnStatus) ? summary.lastActivityAtMs : -Infinity)
      ])
    )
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
        // A Session seen first after the observation began is new, or restored from the archive,
        // which changes no Turn: each of its settlements belongs to the observation.
        const next = observed(update.session, prior, -Infinity)
        this.sessions.set(update.session.id, next)
        this.settle(update.session.id, next)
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
        // An answer the provider has not acknowledged yet is still an answer.
        if (request.selectedOption !== null || (request.question?.answers ?? null) !== null) return
        // A delegated child's Request opens its parent, where the user follows the child.
        const parent = session.parentSessionId
        const target = parent !== undefined && this.sessions.has(parent) ? parent : update.sessionId
        this.notify(target, session, `request:${request.id}`, request.question ? 'question' : 'approval')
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
    // A newer Turn starts its own Requests; the first Turn seen keeps the ones already handled.
    if (current && !same) session.handled.clear()
    const stoppedUnseen = !same && session.stoppingUnseenTurn && (!current || current.settledAtMs !== null)
    if (!same) session.stoppingUnseenTurn = false
    session.turn = {
      id: turn.id,
      position: turn.position,
      status: turn.status,
      settledAtMs: turn.settledAtMs,
      stopping: turn.status === 'stopping' || stoppedUnseen || (same && current?.stopping === true),
      limited: Boolean(turn.limit),
      userStarted: turn.origin === 'user' && !!turn.userMessage && !turn.userMessage.senderSessionId,
      sender: turn.origin === 'user' ? (turn.userMessage?.senderSessionId ?? undefined) : undefined,
      quiet: turn.compaction === 'onReturn' || turn.compaction === 'beforeCacheExpires'
    }
    return true
  }

  /**
   * The Session and its latest Turn agree on how the Turn settled. A completed Turn notifies once
   * the Session is idle; a failed one notifies failure, or usage limit when a limit stopped it,
   * never completion; a stopped or interrupted one notifies nothing. Each settlement is handled
   * once; a Turn resumed after a limit or restart settles again. A delegated child's task work
   * notifies nothing, since its result reaches the parent, whose own Turn then notifies; a Turn the
   * user's own message or another Session's agent started there, or any Turn of a child whose
   * parent no longer exists, notifies like any Session's (GEN-69). A parent's Turn its own child's
   * message started, the notice that the child asks, does not notify its completion: the child's
   * Request already notified and opened the parent.
   */
  private settle(sessionId: string, session: Observed) {
    const turn = session.turn
    if (!turn || turn.status !== session.status || turn.settledAtMs === null) return
    const settlement = `${turn.id}@${turn.settledAtMs}`
    if (settlement === session.handledSettlement || turn.settledAtMs <= session.baseline) return
    if (turn.status === 'completed' && !session.idleAfterCompletion) return
    session.handledSettlement = settlement
    if (this.silentChild(session, turn) || (turn.quiet && turn.status !== 'failed')) return
    if (turn.status === 'failed') this.deliver(sessionId, session, turn.limited ? 'usageLimit' : 'failure')
    else if (turn.status === 'completed' && !turn.stopping && !this.fromOwnChild(sessionId, turn))
      this.deliver(sessionId, session, 'completion')
  }

  /** A Turn of `sessionId` that a message of a child it delegated started (GEN-69). */
  private fromOwnChild(sessionId: string, turn: LatestTurn) {
    return turn.sender !== undefined && this.sessions.get(turn.sender)?.parentSessionId === sessionId
  }

  /**
   * A delegated child's settlement whose result reaches its parent, which still exists. A Turn
   * another Session's agent started by its message reaches that agent, not the parent, and
   * notifies like any Session's (sixth outside review).
   */
  private silentChild(session: Observed, turn: LatestTurn) {
    const parent = session.parentSessionId
    return (
      parent !== undefined &&
      this.sessions.has(parent) &&
      !turn.userStarted &&
      (turn.sender === undefined || turn.sender === parent)
    )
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
