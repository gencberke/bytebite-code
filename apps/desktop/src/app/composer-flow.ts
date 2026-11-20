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
/** Transient composer state of one draft or Session, keyed like its draft. */
export type ComposerTargetStatus = { sending?: boolean; error?: string; dragging?: boolean }
export type ComposerFlowState = {
  drafts: Record<string, { text: string }>
  /** Sending, errors and drags belong to the target that started them, never to the composer in view. */
  targets: Record<string, ComposerTargetStatus>
  attachments?: AttachmentState
}
const idle: ComposerTargetStatus = Object.freeze({})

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
  private readonly dragOwners = new Set<() => void>()
  private readonly unconfirmed = new Map<string, UnconfirmedSend>()
  private readonly source: ComposerSource
  private readonly context: () => ComposerContext

  constructor(source: ComposerSource, context: () => ComposerContext) {
    this.source = source
    this.context = context
    this.state = { drafts: {}, targets: {}, attachments: source.attachments?.read() }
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
    if (!(key in this.state.drafts) && !(key in this.state.targets)) return
    const drafts = { ...this.state.drafts }
    const targets = { ...this.state.targets }
    delete drafts[key]
    delete targets[key]
    this.update({ drafts, targets })
  }

  intake = (origin: AttachmentOrigin, inputs: AttachmentInput[], target = this.target) => {
    if (this.closed) return []
    if (attachmentTargetKey(target) !== attachmentTargetKey(this.target)) {
      this.patch(attachmentTargetKey(this.target), { error: 'Attachment target changed. Choose files again.' })
      return []
    }
    const source = this.source.attachments
    return source && 'intake' in source ? source.intake(target, origin, inputs) : []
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
    if (!this.native || !text || (text.length < 32 * 1024 && new TextEncoder().encode(text).byteLength < 32 * 1024))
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
    const source = this.source.attachments
    if (source && 'pick' in source)
      void source.retry(target, id, isCurrent).catch((error: unknown) => {
        if (isCurrent()) this.patch(attachmentTargetKey(target), { error: String(error) })
      })
    else source?.retry(target, id)
  }

  savedAttachments = (destination: AttachmentDestination) => {
    const source = this.source.attachments
    return source && 'savedForMessage' in source ? source.savedForMessage(destination) : []
  }

  send = async (mode: ComposerSendMode = 'send', expectedTurnId?: string) => {
    const context = this.context()
    const { target, draft, turnId, block, canSubmitDraft, beforeSend, draftRevision = null } = context
    const key = attachmentTargetKey(target)
    // One send at a time per target; other drafts and Sessions stay usable.
    if (this.closed || this.status(target).sending) return
    const fail = (error: string | undefined) => this.patch(key, { error })
    const unconfirmed = this.unconfirmed.get(key)
    if (unconfirmed && this.unchanged(target, unconfirmed)) return this.resend(unconfirmed, context)
    // An edited draft is a new message with its own command id.
    this.unconfirmed.delete(key)
    const selected = target.kind === 'session' ? target.id : undefined
    const work = this.source.workControl
    if (mode !== 'send' && (!selected || !work)) {
      fail('Work control is unavailable for this Session.')
      return
    }
    const steerTurnId = expectedTurnId ?? turnId
    if (mode === 'steer' && (!work?.steer || !steerTurnId)) {
      fail('Steering is unavailable for this Session.')
      return
    }
    if (block && !(block.kind === 'turn-working' && mode !== 'send' && work)) return
    const capturedText = this.state.drafts[key]
    const text = capturedText?.text ?? ''
    const attachmentSource = this.source.attachments
    const attachments = attachmentSource?.draft(target) ?? []
    const native = this.native
    if (attachments.length && (mode === 'steer' || (mode === 'queue' && !native))) {
      fail(native ? 'Messages with attachments can be queued but cannot steer a Turn.' : this.attachmentQueueReason)
      return
    }
    if (!text.trim() && !attachments.length) return
    const crossFeatureBlock = beforeSend()
    if (crossFeatureBlock) {
      fail(crossFeatureBlock)
      return
    }
    let snapshotId: string | undefined
    const mock = attachmentSource && 'admit' in attachmentSource ? attachmentSource : undefined
    if (!native && attachments.length) {
      if (!this.source.submitWithAttachments || !mock) {
        fail('Attachments are unavailable for this Session.')
        return
      }
      const admission = mock.admit(target)
      if (!admission.ready) {
        fail(admission.reason)
        return
      }
      snapshotId = admission.snapshot.id
    }
    this.patch(key, { sending: true, error: undefined })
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
      fail(sendErrorText(error))
    } finally {
      // A Session removed meanwhile keeps no state.
      if (key in this.state.targets) this.patch(key, { sending: false })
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
    const key = attachmentTargetKey(context.target)
    const crossFeatureBlock = context.beforeSend()
    if (crossFeatureBlock) {
      this.patch(key, { error: crossFeatureBlock })
      return
    }
    const capturedText = this.state.drafts[key]
    this.patch(key, { sending: true, error: undefined })
    try {
      const receipt = await this.source.submit(unconfirmed.command)
      if (this.unconfirmed.get(key) === unconfirmed) this.unconfirmed.delete(key)
      this.settle(receipt, context, capturedText, unconfirmed.consumeIds)
    } catch (error) {
      this.patch(key, { error: sendErrorText(error) })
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
    if (!receipt.accepted) {
      this.patch(key, { error: receipt.error ?? 'Message was rejected' })
      return
    }
    if (consumeIds) this.native?.consume(target, consumeIds)
    const current = this.state.drafts
    if (capturedText && current[key] === capturedText) this.update({ drafts: { ...current, [key]: { text: '' } } })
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
