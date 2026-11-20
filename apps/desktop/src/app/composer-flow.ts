import { attachmentTargetKey } from '../app-source/attachment-source.ts'
import type {
  AttachmentDestination,
  AttachmentInput,
  AttachmentOrigin,
  AttachmentState,
  AttachmentTarget
} from '../app-source/attachment-source'
import type { AttachmentDraftContext, SessionSource } from '../app-source/session-source'
import type { ComposerBlock } from '../components/composer/composer-availability'
import type { CommandReceipt } from '../generated/contracts'

export type ComposerSendMode = 'send' | 'queue' | 'steer'
export type ComposerFlowState = {
  drafts: Record<string, { text: string }>
  sending: boolean
  attachments?: AttachmentState
  error?: string
}

type ComposerContext = {
  target: AttachmentTarget
  draft?: AttachmentDraftContext
  turnId?: string
  block?: ComposerBlock
  beforeSend(): string | undefined
  firstMessageAccepted(sessionId: string): void
}

type ComposerSource = Pick<
  SessionSource,
  'attachments' | 'commandId' | 'submit' | 'submitWithAttachments' | 'workControl'
>

/** Owns the renderer's transient message drafts, attachment projection, and send lifecycle. */
export class ComposerFlow {
  private state: ComposerFlowState
  private closed = false
  private readonly listeners = new Set<() => void>()
  private readonly stopAttachments?: () => void
  private readonly source: ComposerSource
  private readonly context: () => ComposerContext

  constructor(source: ComposerSource, context: () => ComposerContext) {
    this.source = source
    this.context = context
    this.state = { drafts: {}, sending: false, attachments: source.attachments?.read() }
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

  get target() {
    return this.context().target
  }

  get draftAttachments() {
    return this.source.attachments?.draft(this.target) ?? []
  }

  get attachmentBlockReason(): string | undefined {
    const blocked = this.draftAttachments.filter((item) => item.status !== 'ready')
    if (!blocked.length) return undefined
    return blocked.some((item) => item.status === 'error')
      ? 'Retry or remove attachments that could not be prepared.'
      : 'Wait for attachments to finish preparing.'
  }

  get attachmentQueueReason(): string | undefined {
    return this.draftAttachments.length
      ? 'Attachments cannot be queued or sent as steering in the mock. Send them after the current work finishes, or remove them.'
      : undefined
  }

  readDraft = (target = this.target) => this.state.drafts[attachmentTargetKey(target)]?.text

  setDraft = (value: string) => {
    const key = attachmentTargetKey(this.target)
    this.update({ drafts: { ...this.state.drafts, [key]: { text: value } } })
  }

  removeSession(sessionId: string) {
    const key = attachmentTargetKey({ kind: 'session', id: sessionId })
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
    return this.source.attachments?.intake(target, origin, inputs) ?? []
  }

  removeAttachment = (id: string) => {
    if (!this.closed) this.source.attachments?.remove(this.target, id)
  }

  retryAttachment = (id: string) => {
    if (!this.closed) this.source.attachments?.retry(this.target, id)
  }

  savedAttachments = (destination: AttachmentDestination) => this.source.attachments?.savedForMessage(destination) ?? []

  send = async (mode: ComposerSendMode = 'send', expectedTurnId?: string) => {
    if (this.closed || this.state.sending) return
    const { target, draft, turnId, block, beforeSend, firstMessageAccepted } = this.context()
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
    const key = attachmentTargetKey(target)
    const capturedText = this.state.drafts[key]
    const text = capturedText?.text ?? ''
    const attachmentSource = this.source.attachments
    const attachments = attachmentSource?.draft(target) ?? []
    if (mode !== 'send' && attachments.length) {
      this.update({ error: this.attachmentQueueReason })
      return
    }
    if (!text.trim() && !attachments.length) return
    const crossFeatureBlock = beforeSend()
    if (crossFeatureBlock) {
      this.update({ error: crossFeatureBlock })
      return
    }
    let snapshotId: string | undefined
    if (attachments.length) {
      if (!this.source.submitWithAttachments || !attachmentSource) {
        this.update({ error: 'Attachments are unavailable for this Session.' })
        return
      }
      const admission = attachmentSource.admit(target)
      if (!admission.ready) {
        this.update({ error: admission.reason })
        return
      }
      snapshotId = admission.snapshot.id
    }
    this.update({ sending: true, error: undefined })
    try {
      let receipt: CommandReceipt
      const commandId = this.source.commandId()
      if (selected && mode !== 'send' && work) {
        receipt = await (mode === 'steer'
          ? work.steer!(selected, text, commandId, steerTurnId!)
          : work.enqueue(selected, text, commandId))
      } else {
        const message = selected
          ? ({ kind: 'sendMessage', commandId, sessionId: selected, text } as const)
          : ({ kind: 'startSession', commandId, text } as const)
        receipt = snapshotId
          ? await this.source.submitWithAttachments!(message, snapshotId, draft)
          : await this.source.submit(message)
      }
      if (!receipt.accepted) {
        if (snapshotId) attachmentSource?.settleSend(snapshotId, { accepted: false })
        this.update({ error: receipt.error ?? 'Message was rejected' })
        return
      }
      const current = this.state.drafts
      if (capturedText && current[key] === capturedText) this.update({ drafts: { ...current, [key]: { text: '' } } })
      if (!this.closed && !selected && receipt.sessionId) firstMessageAccepted(receipt.sessionId)
    } catch (error) {
      if (snapshotId) attachmentSource?.settleSend(snapshotId, { accepted: false })
      this.update({ error: String(error) })
    } finally {
      this.update({ sending: false })
    }
  }

  close() {
    this.closed = true
    this.stopAttachments?.()
    this.listeners.clear()
  }
}
