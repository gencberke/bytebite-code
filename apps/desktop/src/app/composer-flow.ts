import { attachmentTargetKey } from '../app-source/attachment-source.ts'
import type {
  AttachmentDragEvent,
  AttachmentIntakeResult,
  AttachmentState,
  AttachmentTarget,
  NativeAttachmentSource
} from '../app-source/attachment-source'
import { UnconfirmedCommand, type SessionSource } from '../app-source/session-source.ts'
import type { SendBlock } from './send-block'
import type { AttachedMessageTarget, Command, CommandReceipt } from '../generated/contracts'
import type { LaunchPreparation } from './branch-flow'

export type ComposerSendMode = 'send' | 'queue' | 'steer'
type PrimarySendMode = Exclude<ComposerSendMode, 'steer'>
/** Transient composer state of one draft or Session, keyed like its draft. */
export type ComposerTargetStatus = { sending?: boolean; error?: string; dragging?: boolean }
export type ComposerFlowState = {
  drafts: Record<string, { text: string }>
  /** Sending, errors and drags belong to the target that started them, never to the composer in view. */
  targets: Record<string, ComposerTargetStatus>
  attachments?: AttachmentState
}
const idle: ComposerTargetStatus = Object.freeze({})
const DRAFT_STORAGE_KEY = 'sphyrna.composerDrafts.v1'
const PASTED_TEXT_ATTACHMENT_THRESHOLD_BYTES = 100 * 1024

function browserStorage(): Storage | undefined {
  try {
    return typeof window !== 'undefined' ? window.localStorage : undefined
  } catch {
    return undefined
  }
}

function readPersistedDrafts(): Record<string, { text: string }> {
  try {
    const raw = browserStorage()?.getItem(DRAFT_STORAGE_KEY)
    if (!raw) return {}
    const parsed: unknown = JSON.parse(raw)
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return {}
    const drafts: Record<string, { text: string }> = {}
    for (const [key, value] of Object.entries(parsed)) {
      if (typeof value === 'string' && value.length > 0) drafts[key] = { text: value }
    }
    return drafts
  } catch {
    return {}
  }
}

function persistDrafts(drafts: Record<string, { text: string }>) {
  try {
    const storage = browserStorage()
    if (!storage) return
    const nonEmpty: Record<string, string> = {}
    let count = 0
    for (const [key, entry] of Object.entries(drafts)) {
      if (entry.text.length > 0) {
        nonEmpty[key] = entry.text
        count++
      }
    }
    if (count === 0) storage.removeItem(DRAFT_STORAGE_KEY)
    else storage.setItem(DRAFT_STORAGE_KEY, JSON.stringify(nonEmpty))
  } catch {
    // Storage quota or restricted environments never break in-memory drafting.
  }
}

type ComposerContext = {
  target: AttachmentTarget
  /** The engine's draft revision a first message is written against. */
  draftRevision?: string | null
  turnId?: string
  block?: SendBlock
  isCurrent?: () => boolean
  canSubmitDraft?: () => boolean
  /**
   * Runs before a first message is sent, once the send is under way: New session's pending
   * branch is checked out here. Nothing is sent unless it proceeds.
   */
  prepareLaunch?: (draftRevision: string | null) => Promise<LaunchPreparation>
  /** Runs as an accepted action starts; `mode` says which action the user chose. */
  beforeSend(mode: ComposerSendMode): void
  firstMessageAccepted(sessionId: string): void
}

/** A send whose receipt never arrived. Sending the same draft again resends this exact command. */
type UnconfirmedSend = {
  command: Command
  /** The action the user chose; only the same action resends this command. */
  mode: ComposerSendMode
  text: string
  attachmentIds: string[]
  consumeIds?: string[]
}

type ComposerSource = Pick<
  SessionSource,
  'attachments' | 'captureAttachedDraft' | 'commandId' | 'submit' | 'workControl'
>

/** Owns the renderer's transient message drafts, attachment projection, and send lifecycle. */
export class ComposerFlow {
  private state: ComposerFlowState
  private closed = false
  private readonly listeners = new Set<() => void>()
  private readonly stopAttachments?: () => void
  private readonly dragOwners = new Set<() => void>()
  private readonly unconfirmed = new Map<string, Map<ComposerSendMode, UnconfirmedSend>>()
  private readonly source: ComposerSource
  private readonly context: () => ComposerContext

  constructor(source: ComposerSource, context: () => ComposerContext) {
    this.source = source
    this.context = context
    this.state = { drafts: readPersistedDrafts(), targets: {}, attachments: source.attachments?.read() }
    this.stopAttachments = source.attachments?.subscribe(() => {
      this.update({ attachments: source.attachments?.read() })
    })
  }

  read = () => this.state
  subscribe = (listener: () => void) => {
    if (!this.closed) this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  private update(patch: Partial<ComposerFlowState>) {
    if (this.closed) return
    this.state = { ...this.state, ...patch }
    if (patch.drafts) persistDrafts(this.state.drafts)
    for (const listener of this.listeners) listener()
  }

  private patch(key: string, patch: ComposerTargetStatus) {
    this.update({ targets: { ...this.state.targets, [key]: { ...this.state.targets[key], ...patch } } })
  }

  /** The sending, error and drag state of a target; the composer in view by default. */
  status = (target = this.target): ComposerTargetStatus => this.state.targets[attachmentTargetKey(target)] ?? idle

  /** A newer error from another action replaces this target's composer error. */
  dismissError(target = this.target) {
    const key = attachmentTargetKey(target)
    if (this.state.targets[key]?.error !== undefined) this.patch(key, { error: undefined })
  }

  get native(): NativeAttachmentSource | undefined {
    return this.source.attachments
  }

  get target() {
    return this.context().target
  }

  get draftAttachments() {
    return this.source.attachments?.draft(this.target) ?? []
  }

  get attachmentBlockReason(): string | undefined {
    const blocked = this.draftAttachments.filter((item) => item.status !== 'ready')
    if (!blocked.length) return undefined
    if (blocked.some((item) => item.status === 'error'))
      return 'Retry or remove attachments that could not be prepared.'
  }

  readDraft = (target = this.target) => this.state.drafts[attachmentTargetKey(target)]?.text

  setDraft = (value: string) => {
    const key = attachmentTargetKey(this.target)
    if ((this.state.drafts[key]?.text ?? '') === value) return
    this.unconfirmed.delete(key)
    this.update({ drafts: { ...this.state.drafts, [key]: { text: value } } })
  }

  removeSession(sessionId: string) {
    this.native?.removeSession(sessionId)
    const key = attachmentTargetKey({ kind: 'session', id: sessionId })
    this.unconfirmed.delete(key)
    if (!(key in this.state.drafts) && !(key in this.state.targets)) return
    const drafts = { ...this.state.drafts }
    const targets = { ...this.state.targets }
    delete drafts[key]
    delete targets[key]
    this.update({ drafts, targets })
  }

  private showIntake(target: AttachmentTarget, { reason }: AttachmentIntakeResult) {
    this.patch(attachmentTargetKey(target), { error: reason })
  }

  pick = async () => {
    const { target, isCurrent = () => true } = this.context()
    try {
      if (this.native && !this.closed) {
        const result = await this.native.pick(target, isCurrent)
        if (isCurrent() && (result.ids.length || result.reason)) this.showIntake(target, result)
      }
    } catch (error) {
      if (isCurrent()) this.patch(attachmentTargetKey(target), { error: String(error) })
    }
  }

  files = (origin: 'drop' | 'paste', files: File[]) => {
    const target = this.target
    if (this.native && !this.closed) this.showIntake(target, this.native.files(target, origin, files))
  }

  pasteText = (text: string) => {
    if (
      !this.native ||
      !text ||
      (text.length < PASTED_TEXT_ATTACHMENT_THRESHOLD_BYTES &&
        new TextEncoder().encode(text).byteLength < PASTED_TEXT_ATTACHMENT_THRESHOLD_BYTES)
    )
      return false
    const names = new Set(this.draftAttachments.map((item) => item.name.toLowerCase()))
    let name = 'pasted-text.txt'
    for (let i = 2; names.has(name); i++) name = `pasted-text-${i}.txt`
    this.files('paste', [new File([text], name, { type: 'text/plain' })])
    return true
  }

  /**
   * Native file drops for a mounted, visible composer. Nothing listens while no
   * composer is in view, and `accepts` refuses a gesture while the composer is
   * covered or switching, so such a drop attaches nothing. Returns the release.
   */
  listenDrag = (accepts: () => boolean) => {
    const native = this.native
    if (!native || this.closed) return () => {}
    let owned = true
    let stopListening: (() => void) | undefined
    let drop: { id: number; target: AttachmentTarget; isCurrent: () => boolean } | undefined
    const end = () => {
      if (drop) this.patch(attachmentTargetKey(drop.target), { dragging: false })
      drop = undefined
    }
    const onDrag = (event: AttachmentDragEvent) => {
      if (!owned || this.closed) return
      if (event.kind === 'enter') {
        end()
        if (!accepts()) return
        const { target, isCurrent = () => true } = this.context()
        drop = { id: event.id, target, isCurrent }
        this.patch(attachmentTargetKey(target), { dragging: true })
      } else if (drop?.id === event.id) {
        const { target, isCurrent } = drop
        end()
        if (event.kind === 'drop' && accepts() && isCurrent())
          this.showIntake(target, native.paths(target, 'drop', event.paths))
      }
    }
    const release = () => {
      owned = false
      this.dragOwners.delete(release)
      stopListening?.()
      end()
    }
    this.dragOwners.add(release)
    native.listenDrag(onDrag).then(
      (stop) => {
        if (owned) stopListening = stop
        else stop()
      },
      (error: unknown) => {
        if (owned) this.patch(attachmentTargetKey(this.target), { error: String(error) })
      }
    )
    return release
  }

  removeAttachment = (id: string) => {
    const target = this.target
    if (this.closed || this.status(target).sending) return
    const result = this.source.attachments?.remove(target, id)
    if (result) void result.catch((error: unknown) => this.patch(attachmentTargetKey(target), { error: String(error) }))
  }

  retryAttachment = (id: string) => {
    if (this.closed) return
    const { target, isCurrent = () => true } = this.context()
    void this.source.attachments?.retry(target, id, isCurrent).catch((error: unknown) => {
      if (isCurrent()) this.patch(attachmentTargetKey(target), { error: String(error) })
    })
  }

  /** Enter keeps resolving the latest uncertain primary action after the live mode changes. */
  retryPrimaryMode(): PrimarySendMode | undefined {
    const target = this.target
    const attempts = this.unconfirmed.get(attachmentTargetKey(target))
    let mode: PrimarySendMode | undefined
    if (attempts)
      for (const pending of attempts.values()) {
        if (pending.mode !== 'steer' && this.unchanged(target, pending)) mode = pending.mode
      }
    return mode
  }

  canRetrySteer(turnId: string) {
    return this.retryOf(this.target, 'steer', turnId) !== undefined
  }

  send = async (mode: ComposerSendMode = 'send', expectedTurnId?: string) => {
    const context = this.context()
    const { target, turnId, block, canSubmitDraft, beforeSend, draftRevision = null } = context
    const key = attachmentTargetKey(target)
    // One send at a time per target; other drafts and Sessions stay usable.
    if (this.closed || this.status(target).sending) return
    const fail = (error: string | undefined) => this.patch(key, { error })
    const steerTurnId = expectedTurnId ?? turnId
    const unconfirmed = this.retryOf(target, mode, steerTurnId)
    if (unconfirmed) return this.resend(unconfirmed, context)
    // Another action gets a new id. Keep this draft's earlier retry information if the
    // new action is refused, so it still resolves to the original command when repeated.
    const selected = target.kind === 'session' ? target.id : undefined
    const work = this.source.workControl
    if (mode !== 'send' && (!selected || !work)) {
      fail('Work control is unavailable for this Session.')
      return
    }
    if (mode === 'steer' && (!work?.steer || !steerTurnId)) {
      fail('Steering is unavailable for this Session.')
      return
    }
    // Queue and Steer reach a working or finishing Turn; a plain Send waits, and the composer shows why.
    const busyTurn = block?.kind === 'turn-working' || block?.kind === 'turn-finishing'
    if (block && !(busyTurn && mode !== 'send' && work)) return
    const capturedText = this.state.drafts[key]
    const text = capturedText?.text ?? ''
    const native = this.native
    const attachments = native?.draft(target) ?? []
    if (attachments.length && mode === 'steer') {
      fail('Messages with attachments can be queued but cannot steer a Turn.')
      return
    }
    if (!text.trim() && !attachments.length) return
    beforeSend(mode)
    this.patch(key, { sending: true, error: undefined })
    let consumeIds: string[] | undefined
    try {
      if (!selected && context.prepareLaunch) {
        const prepared = await context.prepareLaunch(draftRevision)
        if (this.closed) return
        if (!prepared.proceed) {
          if (prepared.error !== undefined) fail(prepared.error)
          return
        }
        // Preparing the branch waited on the engine; the draft may target something else now.
        if (canSubmitDraft && !canSubmitDraft()) {
          fail('The draft changed before its branch was ready. Send again from the intended draft.')
          return
        }
      }
      let receipt: CommandReceipt
      const commandId = this.source.commandId()
      if (native && attachments.length) {
        const modelSelection = selected ? work?.read().sessions[selected]?.next.selection : undefined
        const submission: AttachedMessageTarget =
          selected && mode === 'queue' && modelSelection
            ? { kind: 'queue', sessionId: selected, modelSelection }
            : selected
              ? { kind: 'session', sessionId: selected }
              : { kind: 'draft', expectedDraftRevision: draftRevision }
        if (mode === 'queue' && submission.kind !== 'queue') {
          fail('The current model is unavailable for queued work.')
          return
        }
        const launch = submission.kind === 'draft' ? this.source.captureAttachedDraft?.() : undefined
        const prepared = await native.prepareSend(
          target,
          attachments.map((item) => item.id)
        )
        if (this.closed) return
        if (!prepared.ready) {
          fail(prepared.reason)
          return
        }
        // A new draft has no saved Session identifier at the host. Refuse a
        // delayed Send if navigation or reconfiguration replaced that target.
        if (!selected && canSubmitDraft && !canSubmitDraft()) {
          fail('The draft changed before its attachments were ready. Send again from the intended draft.')
          return
        }
        const command = {
          kind: 'submitAttachedMessage',
          commandId,
          target: submission,
          text,
          attachmentIds: prepared.attachmentIds
        } as const
        consumeIds = prepared.clientIds
        receipt = await (launch ? launch(command, canSubmitDraft ?? (() => true)) : this.source.submit(command))
      } else if (selected && mode !== 'send' && work) {
        receipt = await (mode === 'steer'
          ? work.steer!(selected, text, commandId, steerTurnId!)
          : work.enqueue(selected, text, commandId))
      } else {
        const message = selected
          ? ({ kind: 'sendMessage', commandId, sessionId: selected, text } as const)
          : ({ kind: 'startSession', commandId, text, expectedDraftRevision: draftRevision } as const)
        receipt = await this.source.submit(message)
      }
      this.settle(receipt, context, capturedText, consumeIds)
    } catch (error) {
      if (!(key in this.state.targets)) return
      if (error instanceof UnconfirmedCommand && this.state.drafts[key] === capturedText) {
        this.rememberUnconfirmed(key, {
          command: error.command,
          mode,
          text,
          attachmentIds: attachments.map((item) => item.id),
          consumeIds
        })
      }
      fail(sendErrorText(error))
    } finally {
      // A Session removed meanwhile keeps no state.
      if (key in this.state.targets) this.patch(key, { sending: false })
    }
  }

  private rememberUnconfirmed(key: string, pending: UnconfirmedSend) {
    const attempts = this.unconfirmed.get(key) ?? new Map<ComposerSendMode, UnconfirmedSend>()
    // Keep at most one attempt per mode in order of the user's actions.
    attempts.delete(pending.mode)
    attempts.set(pending.mode, pending)
    this.unconfirmed.set(key, attempts)
  }

  private retryOf(target: AttachmentTarget, mode: ComposerSendMode, steerTurnId?: string) {
    const pending = this.unconfirmed.get(attachmentTargetKey(target))?.get(mode)
    if (!pending || !this.unchanged(target, pending)) return undefined
    if (pending.command.kind === 'steerTurn' && pending.command.expectedTurnId !== steerTurnId) return undefined
    return pending
  }

  private unchanged(target: AttachmentTarget, unconfirmed: UnconfirmedSend) {
    const ids = this.source.attachments?.draft(target).map((item) => item.id) ?? []
    return (
      (this.readDraft(target) ?? '') === unconfirmed.text &&
      ids.length === unconfirmed.attachmentIds.length &&
      ids.every((id, index) => id === unconfirmed.attachmentIds[index])
    )
  }

  /** Resolve an unconfirmed send with its original command id, content and target. */
  private async resend(unconfirmed: UnconfirmedSend, context: ComposerContext) {
    const key = attachmentTargetKey(context.target)
    context.beforeSend(unconfirmed.mode)
    const capturedText = this.state.drafts[key]
    this.patch(key, { sending: true, error: undefined })
    try {
      const receipt = await this.source.submit(unconfirmed.command)
      this.unconfirmed.get(key)?.delete(unconfirmed.mode)
      this.settle(receipt, context, capturedText, unconfirmed.consumeIds)
    } catch (error) {
      if (error instanceof UnconfirmedCommand && this.unconfirmed.get(key)?.get(unconfirmed.mode) === unconfirmed)
        this.rememberUnconfirmed(key, unconfirmed)
      if (key in this.state.targets) this.patch(key, { error: sendErrorText(error) })
    } finally {
      // A Session removed meanwhile keeps no state.
      if (key in this.state.targets) this.patch(key, { sending: false })
    }
  }

  private settle(
    receipt: CommandReceipt,
    { target, firstMessageAccepted }: ComposerContext,
    capturedText: { text: string } | undefined,
    consumeIds: string[] | undefined
  ) {
    const key = attachmentTargetKey(target)
    if (!(key in this.state.targets)) return
    if (!receipt.accepted) {
      this.patch(key, { error: receipt.error ?? 'Message was rejected' })
      return
    }
    if (consumeIds) this.native?.consume(target, consumeIds)
    const current = this.state.drafts
    if (current[key] === capturedText) {
      this.unconfirmed.delete(key)
      if (capturedText) this.update({ drafts: { ...current, [key]: { text: '' } } })
    }
    if (!this.closed && target.kind !== 'session' && receipt.sessionId) firstMessageAccepted(receipt.sessionId)
  }

  close() {
    for (const release of [...this.dragOwners]) release()
    this.closed = true
    this.stopAttachments?.()
    this.listeners.clear()
  }
}

function sendErrorText(error: unknown) {
  return error instanceof UnconfirmedCommand
    ? `The message may not have been sent (${error.message}). Send again to retry it.`
    : String(error)
}
