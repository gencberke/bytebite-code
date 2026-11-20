import { attachmentTargetKey } from '../app-source/attachment-source.ts'
import type {
  AttachmentDestination,
  AttachmentDragEvent,
  AttachmentIntakeResult,
  AttachmentInput,
  AttachmentOrigin,
  AttachmentState,
  AttachmentTarget,
  NativeAttachmentSource
} from '../app-source/attachment-source'
import { UnconfirmedCommand, type AttachmentDraftContext, type SessionSource } from '../app-source/session-source.ts'
import type { ComposerBlock } from '../components/composer/composer-availability'
import type { AttachedMessageTarget, Command, CommandReceipt } from '../generated/contracts'

export type ComposerSendMode = 'send' | 'queue' | 'steer'
export type ComposerFlowState = {
  drafts: Record<string, { text: string }>
  sending: boolean
  attachments?: AttachmentState
  error?: string
  dragging?: boolean
}

type ComposerContext = {
  target: AttachmentTarget
  draft?: AttachmentDraftContext
  /** The engine's draft revision a first message is written against. */
  draftRevision?: string | null
  turnId?: string
  block?: ComposerBlock
  isCurrent?: () => boolean
  canSubmitDraft?: () => boolean
  beforeSend(): string | undefined
  firstMessageAccepted(sessionId: string): void
}

/** A send whose receipt never arrived. Sending the same draft again resends this exact command. */
type UnconfirmedSend = {
  command: Command
  text: string
  attachmentIds: string[]
  consumeIds?: string[]
}

type ComposerSource = Pick<
  SessionSource,
  'attachments' | 'captureAttachedDraft' | 'commandId' | 'submit' | 'submitWithAttachments' | 'workControl'
>

/** Owns the renderer's transient message drafts, attachment projection, and send lifecycle. */
export class ComposerFlow {
  private state: ComposerFlowState
  private closed = false
  private readonly listeners = new Set<() => void>()
  private readonly stopAttachments?: () => void
  private stopDrag?: () => void
  private drop?: { id: number; target: AttachmentTarget; isCurrent: () => boolean }
  private readonly unconfirmed = new Map<string, UnconfirmedSend>()
  private readonly source: ComposerSource
  private readonly context: () => ComposerContext

  constructor(source: ComposerSource, context: () => ComposerContext) {
    this.source = source
    this.context = context
    this.state = { drafts: {}, sending: false, attachments: source.attachments?.read() }
    this.stopAttachments = source.attachments?.subscribe(() => {
      this.update({ attachments: source.attachments?.read() })
    })
    this.native?.listenDrag(this.drag).then(
      (stop) => {
        if (this.closed) stop()
        else this.stopDrag = stop
      },
      (error: unknown) => this.update({ error: String(error) })
    )
  }

  read = () => this.state
  subscribe = (listener: () => void) => {
    if (!this.closed) this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  private update(patch: Partial<ComposerFlowState>) {
    if (this.closed) return
    this.state = { ...this.state, ...patch }
    for (const listener of this.listeners) listener()
  }

  get native(): NativeAttachmentSource | undefined {
    const source = this.source.attachments
    return source && 'pick' in source ? source : undefined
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
    if (!this.native) return 'Wait for attachments to finish preparing.'
  }

  get attachmentQueueReason(): string | undefined {
    return !this.native && this.draftAttachments.length
      ? 'Attachments cannot be queued or sent as steering in the mock. Send them after the current work finishes, or remove them.'
      : undefined
  }

  readDraft = (target = this.target) => this.state.drafts[attachmentTargetKey(target)]?.text

  setDraft = (value: string) => {
    const key = attachmentTargetKey(this.target)
    this.update({ drafts: { ...this.state.drafts, [key]: { text: value } } })
  }

  removeSession(sessionId: string) {
    this.native?.removeSession(sessionId)
    const key = attachmentTargetKey({ kind: 'session', id: sessionId })
    this.unconfirmed.delete(key)
    if (!(key in this.state.drafts)) return
    const drafts = { ...this.state.drafts }
    delete drafts[key]
    this.update({ drafts })
  }

  intake = (origin: AttachmentOrigin, inputs: AttachmentInput[], target = this.target) => {
    if (this.closed) return []
    if (attachmentTargetKey(target) !== attachmentTargetKey(this.target)) {
      this.update({ error: 'Attachment target changed. Choose files again.' })
      return []
    }
    const source = this.source.attachments
    return source && 'intake' in source ? source.intake(target, origin, inputs) : []
  }

  private showIntake({ reason }: AttachmentIntakeResult) {
    this.update({ error: reason })
  }

  pick = async () => {
    const { target, isCurrent = () => true } = this.context()
    try {
      if (this.native && !this.closed) {
        const result = await this.native.pick(target, isCurrent)
        if (isCurrent() && (result.ids.length || result.reason)) this.showIntake(result)
      }
    } catch (error) {
      if (isCurrent()) this.update({ error: String(error) })
    }
  }

  files = (origin: 'drop' | 'paste', files: File[]) => {
    if (this.native && !this.closed) this.showIntake(this.native.files(this.target, origin, files))
  }

  pasteText = (text: string) => {
    if (!this.native || !text || (text.length < 32 * 1024 && new TextEncoder().encode(text).byteLength < 32 * 1024))
      return false
    const names = new Set(this.draftAttachments.map((item) => item.name.toLowerCase()))
    let name = 'pasted-text.txt'
    for (let i = 2; names.has(name); i++) name = `pasted-text-${i}.txt`
    this.files('paste', [new File([text], name, { type: 'text/plain' })])
    return true
  }

  private drag = (event: AttachmentDragEvent) => {
    if (!this.native || this.closed) return
    if (event.kind === 'enter') {
      const { target, isCurrent = () => true } = this.context()
      this.drop = { id: event.id, target, isCurrent }
      this.update({ dragging: true })
    } else if (this.drop?.id === event.id) {
      const { target, isCurrent } = this.drop
      this.drop = undefined
      this.update({ dragging: false })
      if (event.kind === 'drop' && isCurrent()) this.showIntake(this.native.paths(target, 'drop', event.paths))
    }
  }

  removeAttachment = (id: string) => {
    if (this.closed || this.state.sending) return
    const result = this.source.attachments?.remove(this.target, id)
    if (result) void result.catch((error: unknown) => this.update({ error: String(error) }))
  }

  retryAttachment = (id: string) => {
    if (this.closed) return
    const { target, isCurrent = () => true } = this.context()
    const source = this.source.attachments
    if (source && 'pick' in source)
      void source.retry(target, id, isCurrent).catch((error: unknown) => {
        if (isCurrent()) this.update({ error: String(error) })
      })
    else source?.retry(target, id)
  }

  savedAttachments = (destination: AttachmentDestination) => {
    const source = this.source.attachments
    return source && 'savedForMessage' in source ? source.savedForMessage(destination) : []
  }

  send = async (mode: ComposerSendMode = 'send', expectedTurnId?: string) => {
    if (this.closed || this.state.sending) return
    const context = this.context()
    const { target, draft, turnId, block, canSubmitDraft, beforeSend, draftRevision = null } = context
    const key = attachmentTargetKey(target)
    const unconfirmed = this.unconfirmed.get(key)
    if (unconfirmed && this.unchanged(target, unconfirmed)) return this.resend(unconfirmed, context)
    // An edited draft is a new message with its own command id.
    this.unconfirmed.delete(key)
    const selected = target.kind === 'session' ? target.id : undefined
    const work = this.source.workControl
    if (mode !== 'send' && (!selected || !work)) {
      this.update({ error: 'Work control is unavailable for this Session.' })
      return
    }
    const steerTurnId = expectedTurnId ?? turnId
    if (mode === 'steer' && (!work?.steer || !steerTurnId)) {
      this.update({ error: 'Steering is unavailable for this Session.' })
      return
    }
    if (block && !(block.kind === 'turn-working' && mode !== 'send' && work)) return
    const capturedText = this.state.drafts[key]
    const text = capturedText?.text ?? ''
    const attachmentSource = this.source.attachments
    const attachments = attachmentSource?.draft(target) ?? []
    const native = this.native
    if (attachments.length && (mode === 'steer' || (mode === 'queue' && !native))) {
      this.update({
        error: native ? 'Messages with attachments can be queued but cannot steer a Turn.' : this.attachmentQueueReason
      })
      return
    }
    if (!text.trim() && !attachments.length) return
    const crossFeatureBlock = beforeSend()
    if (crossFeatureBlock) {
      this.update({ error: crossFeatureBlock })
      return
    }
    let snapshotId: string | undefined
    const mock = attachmentSource && 'admit' in attachmentSource ? attachmentSource : undefined
    if (!native && attachments.length) {
      if (!this.source.submitWithAttachments || !mock) {
        this.update({ error: 'Attachments are unavailable for this Session.' })
        return
      }
      const admission = mock.admit(target)
      if (!admission.ready) {
        this.update({ error: admission.reason })
        return
      }
      snapshotId = admission.snapshot.id
    }
    this.update({ sending: true, error: undefined })
    let consumeIds: string[] | undefined
    try {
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
          this.update({ error: 'The current model is unavailable for queued work.' })
          return
        }
        const launch = submission.kind === 'draft' ? this.source.captureAttachedDraft?.() : undefined
        const prepared = await native.prepareSend(
          target,
          attachments.map((item) => item.id)
        )
        if (this.closed) return
        if (!prepared.ready) {
          this.update({ error: prepared.reason })
          return
        }
        // A new draft has no saved Session identifier at the host. Refuse a
        // delayed Send if navigation or reconfiguration replaced that target.
        if (!selected && canSubmitDraft && !canSubmitDraft()) {
          this.update({
            error: 'The draft changed before its attachments were ready. Send again from the intended draft.'
          })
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
        receipt = snapshotId
          ? await this.source.submitWithAttachments!(message, snapshotId, draft)
          : await this.source.submit(message)
      }
      if (!receipt.accepted && snapshotId) mock?.settleSend(snapshotId, { accepted: false })
      this.settle(receipt, context, capturedText, consumeIds)
    } catch (error) {
      if (snapshotId) mock?.settleSend(snapshotId, { accepted: false })
      if (error instanceof UnconfirmedCommand)
        this.unconfirmed.set(key, {
          command: error.command,
          text,
          attachmentIds: attachments.map((item) => item.id),
          consumeIds
        })
      this.update({ error: sendErrorText(error) })
    } finally {
      this.update({ sending: false })
    }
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
    const crossFeatureBlock = context.beforeSend()
    if (crossFeatureBlock) {
      this.update({ error: crossFeatureBlock })
      return
    }
    const key = attachmentTargetKey(context.target)
    const capturedText = this.state.drafts[key]
    this.update({ sending: true, error: undefined })
    try {
      const receipt = await this.source.submit(unconfirmed.command)
      if (this.unconfirmed.get(key) === unconfirmed) this.unconfirmed.delete(key)
      this.settle(receipt, context, capturedText, unconfirmed.consumeIds)
    } catch (error) {
      this.update({ error: sendErrorText(error) })
    } finally {
      this.update({ sending: false })
    }
  }

  private settle(
    receipt: CommandReceipt,
    { target, firstMessageAccepted }: ComposerContext,
    capturedText: { text: string } | undefined,
    consumeIds: string[] | undefined
  ) {
    if (!receipt.accepted) {
      this.update({ error: receipt.error ?? 'Message was rejected' })
      return
    }
    if (consumeIds) this.native?.consume(target, consumeIds)
    const key = attachmentTargetKey(target)
    const current = this.state.drafts
    if (capturedText && current[key] === capturedText) this.update({ drafts: { ...current, [key]: { text: '' } } })
    if (!this.closed && target.kind !== 'session' && receipt.sessionId) firstMessageAccepted(receipt.sessionId)
  }

  close() {
    this.closed = true
    this.stopAttachments?.()
    this.stopDrag?.()
    this.listeners.clear()
  }
}

function sendErrorText(error: unknown) {
  return error instanceof UnconfirmedCommand
    ? `The message may not have been sent (${error.message}). Send again to retry it.`
    : String(error)
}
