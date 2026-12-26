import type { QuestionDraft } from './session-controller.ts'
import type { SessionSource } from '@/app-source/session-source'
import type { Command, SessionSummary, Snapshot } from '@/generated/contracts'
import { quotedMessage, type SideChatDraft } from '../lib/side-chat-draft.ts'
import { setSideChatTab } from '../app-source/side-panel-source.ts'

const empty: SideChatDraft = { text: '', quotes: [] }
type SideState = {
  summary?: SessionSummary
  draft: SideChatDraft
  sent?: SideChatDraft
  focus: number
  sending?: boolean
  stopping?: boolean
  closing?: boolean
  confirm?: boolean
  error?: string
  unconfirmed?: { command: Command; draft: SideChatDraft }
  undo?: { sessionId?: string; draft: SideChatDraft; sent?: SideChatDraft; until: number }
}
const initial: SideState = { draft: empty, focus: 0 }
const busy = (row?: SessionSummary) =>
  row?.latestTurnStatus === 'working' || row?.latestTurnStatus === 'stopping' || !!row?.pendingRequests

/** One owner across panel remounts and split panes. Never target the current selection from an async callback. */
export class SideChats {
  private entries = new Map<string, SideState>()
  private listeners = new Set<() => void>()
  private timers = new Map<string, ReturnType<typeof setTimeout>>()
  private previous?: SessionSummary[]
  private visible: SessionSummary[] = []
  readonly questions = new Map<string, Map<string, QuestionDraft>>()
  private source: SessionSource
  constructor(source: SessionSource) {
    this.source = source
  }

  // A remote pane can browse files, but its protocol only sends ordinary
  // messages. It cannot start or discard a temporary host conversation.
  get available() {
    return this.source.draftScope === undefined && !!this.source.createPane && !!this.source.sidePanels
  }

  subscribe = (notify: () => void) => {
    this.listeners.add(notify)
    return () => {
      this.listeners.delete(notify)
    }
  }
  read = (parent: string) => this.entries.get(parent) ?? initial
  private patch(parent: string, patch: Partial<SideState>) {
    this.entries.set(parent, { ...this.read(parent), ...patch })
    for (const listener of this.listeners) listener()
  }

  // Engine snapshots include side Sessions for history and work control, but
  // ordinary navigation, model memory and the sidebar only see their parents.
  project(snapshot: Snapshot) {
    if (this.previous !== snapshot.sessions) {
      this.previous = snapshot.sessions
      if (!this.entries.size && !snapshot.sessions.some((row) => row.sideChatParentId)) {
        this.visible = snapshot.sessions
        return snapshot
      }
      const visible = snapshot.sessions.filter((row) => !row.sideChatParentId)
      if (visible.length !== this.visible.length || visible.some((row, index) => this.visible[index] !== row))
        this.visible = visible
      const parents = new Set(visible.map((row) => row.id))
      const active = new Map(
        snapshot.sessions.flatMap((row) =>
          row.sideChatParentId && !row.sideChatExpiresAtMs ? [[row.sideChatParentId, row] as const] : []
        )
      )
      for (const id of this.questions.keys()) {
        if (!snapshot.sessions.some((row) => row.id === id && row.pendingRequests)) this.questions.delete(id)
      }
      for (const [parent, summary] of active) {
        const previous = this.read(parent)
        if (previous.summary !== summary)
          this.patch(parent, { summary, stopping: previous.summary?.id === summary.id && previous.stopping })
      }
      for (const [parent, chat] of this.entries) {
        if (!parents.has(parent)) {
          this.entries.delete(parent)
          clearTimeout(this.timers.get(parent))
          this.timers.delete(parent)
          for (const listener of this.listeners) listener()
        } else if (chat.summary && !active.has(parent)) this.patch(parent, { summary: undefined, stopping: false })
      }
    }
    return this.visible.length === snapshot.sessions.length ? snapshot : { ...snapshot, sessions: this.visible }
  }

  private show(parent: string, open: boolean) {
    const panels = this.source.sidePanels
    if (panels) setSideChatTab(panels, parent, open)
  }
  open(parent: string, quote?: string) {
    const chat = this.read(parent)
    if (quote) this.change(parent, { ...chat.draft, quotes: [...chat.draft.quotes, { quote, comment: '' }] })
    this.patch(parent, { focus: chat.focus + 1 })
    this.show(parent, true)
  }
  change(parent: string, draft: SideChatDraft) {
    if (this.read(parent).closing) return
    this.patch(parent, {
      draft,
      undo: undefined,
      error: this.read(parent).unconfirmed ? this.read(parent).error : undefined
    })
  }
  error(parent: string, error: string) {
    this.patch(parent, { error })
  }
  /** Stop the side Turn through its control, even before the visible pane has loaded one. */
  async stop(parent: string) {
    const chat = this.read(parent)
    const id = chat.summary?.id
    if (!id || chat.stopping || chat.sending || chat.closing || chat.summary?.latestTurnStatus !== 'working') return
    this.patch(parent, { stopping: true, error: undefined })
    try {
      const control = await this.source.historyReader.control(id)
      if (this.read(parent).summary?.id !== id) return
      const turn = control.latestTurn
      if (!turn) throw Error('The side task is not available yet.')
      if (turn.status !== 'working' || chat.summary?.latestTurnStartedAtMs !== control.summary.latestTurnStartedAtMs)
        return
      const receipt = await this.source.submit({
        kind: 'interrupt',
        sessionId: id,
        turnId: turn.id,
        commandId: this.source.commandId()
      })
      if (!receipt.accepted) throw Error(receipt.error ?? 'Could not stop Side chat.')
    } catch (error) {
      if (this.read(parent).summary?.id === id) this.patch(parent, { error: String(error) })
    } finally {
      if (this.read(parent).summary?.id === id) this.patch(parent, { stopping: false })
    }
  }
  async send(parent: string, retry?: SideChatDraft) {
    const chat = this.read(parent)
    const draft = chat.unconfirmed?.draft ?? retry ?? chat.draft
    const text = quotedMessage(draft)
    if (chat.sending || chat.closing || (!chat.unconfirmed && busy(chat.summary)) || (!text && !chat.unconfirmed))
      return
    const command: Command = chat.unconfirmed?.command ?? {
      kind: chat.summary ? 'sendMessage' : 'startSideChat',
      sessionId: chat.summary?.id ?? parent,
      commandId: this.source.commandId(),
      text
    }
    this.patch(parent, { sending: true, error: undefined, undo: undefined })
    try {
      const receipt = await this.source.submit(command)
      if (!this.entries.has(parent)) return
      if (!receipt.accepted) {
        this.patch(parent, { unconfirmed: undefined, error: receipt.error ?? 'Side chat did not accept this message.' })
        return
      }
      this.patch(parent, {
        sent: draft,
        unconfirmed: undefined,
        draft: this.read(parent).draft === draft ? empty : this.read(parent).draft
      })
    } catch (error) {
      // A manual reconciliation reuses the engine receipt. Never send a new command on reconnect.
      if (this.entries.has(parent)) this.patch(parent, { unconfirmed: { command, draft }, error: String(error) })
    } finally {
      if (this.entries.has(parent)) this.patch(parent, { sending: false })
    }
  }

  private async setClosed(id: string, closed: boolean) {
    const command: Command = { kind: 'setSideChatClosed', sessionId: id, closed, commandId: this.source.commandId() }
    // The receipt can be lost after commit. Reconcile the exact operation once.
    const receipt = await this.source.submit(command).catch(() => this.source.submit(command))
    if (!receipt.accepted) throw Error(receipt.error ?? 'Could not update Side chat.')
  }

  cancel(parent: string) {
    this.patch(parent, { confirm: false })
  }
  async discard(parent: string, confirmed = false) {
    const chat = this.read(parent)
    if (chat.closing || chat.sending) return
    if (chat.unconfirmed) {
      this.error(parent, 'Check the previous send before closing this chat.')
      this.show(parent, true)
      return
    }
    const id = chat.summary?.id
    const background = () => !!id && this.source.backgroundTasks?.backgroundTaskSessions().has(id)
    if (id && !confirmed && (busy(chat.summary) || background())) {
      this.patch(parent, { confirm: true })
      return
    }
    this.patch(parent, { closing: true, confirm: false, error: undefined })
    try {
      if (id) {
        if (confirmed) {
          const control = await this.source.historyReader.control(id)
          if (control.latestTurn?.status === 'working') {
            const stop = await this.source.submit({
              kind: 'interrupt',
              sessionId: id,
              turnId: control.latestTurn.id,
              commandId: this.source.commandId()
            })
            if (!stop.accepted) throw Error(stop.error ?? 'Could not stop Side chat.')
          }
          if (background()) {
            const stop = await this.source.backgroundTasks!.stopAllTasks(id, this.source.commandId())
            if (!stop.accepted) throw Error(stop.error ?? 'Could not stop background work.')
          }
          const deadline = Date.now() + 10000
          while (busy(this.read(parent).summary) || background()) {
            if (Date.now() >= deadline) throw Error('Still stopping. Check the side task before closing.')
            await new Promise((resolve) => setTimeout(resolve, 100))
          }
          if (this.read(parent).summary?.latestTurnStatus === 'failed' && chat.summary?.latestTurnStatus !== 'failed')
            throw Error('Side chat failed while stopping. Check the error before closing.')
        }
        await this.setClosed(id, true)
      }
      if (!this.entries.has(parent)) return
      if (id || chat.draft.text || chat.draft.quotes.length) {
        const undo = { sessionId: id, draft: chat.draft, sent: chat.sent, until: Date.now() + 10000 }
        this.patch(parent, { summary: undefined, draft: empty, sent: undefined, undo, unconfirmed: undefined })
        clearTimeout(this.timers.get(parent))
        this.timers.set(
          parent,
          setTimeout(() => {
            this.timers.delete(parent)
            if (this.read(parent).undo === undo) this.patch(parent, { undo: undefined })
          }, 10000)
        )
      }
      this.show(parent, false)
    } catch (error) {
      this.error(parent, String(error))
      this.show(parent, true)
    } finally {
      if (this.entries.has(parent)) this.patch(parent, { closing: false })
    }
  }
  async undo(parent: string) {
    const { undo, closing } = this.read(parent)
    if (!undo || closing || undo.until <= Date.now()) return
    this.patch(parent, { closing: true })
    try {
      if (undo.sessionId) {
        await this.setClosed(undo.sessionId, false)
      }
      if (!this.entries.has(parent)) return
      this.patch(parent, { draft: undo.draft, sent: undo.sent, undo: undefined })
      this.open(parent)
    } catch (error) {
      this.error(parent, String(error))
      this.show(parent, true)
    } finally {
      if (this.entries.has(parent)) this.patch(parent, { closing: false })
    }
  }
  close() {
    this.questions.clear()
    this.listeners.clear()
    this.entries.clear()
    for (const timer of this.timers.values()) clearTimeout(timer)
    this.timers.clear()
  }
}
