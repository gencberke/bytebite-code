// Provisional mock seam. Samples are supplied in memory; they do not establish
// real file extraction, editor launching, or any provider's attachment support.
export type AttachmentTarget = { kind: 'draft' | 'session'; id: string }
export type AttachmentOrigin = 'select' | 'drop' | 'paste'
export type AttachmentProfile = 'ready' | 'unreadable' | 'unsupported' | 'scanned-document'
export type AttachmentSample = { imageDataUrl?: string; text?: string }
export type AttachmentInput = {
  name: string
  type: string
  size: number
  sample?: AttachmentSample
  /** A simulated outcome, not a provider capability or a file size policy. */
  profile?: AttachmentProfile
}
export type DraftAttachment = {
  id: string
  origin: AttachmentOrigin
  name: string
  type: string
  size: number
  kind: 'image' | 'file'
  status: 'preparing' | 'ready' | 'error'
  preview?: AttachmentSample
  error?: string
}
export type PreparedAttachment = DraftAttachment & { status: 'ready' }
export type AttachmentSendSnapshot = {
  id: string
  target: AttachmentTarget
  attachments: PreparedAttachment[]
}
export type AttachmentAdmission =
  { ready: true; snapshot: AttachmentSendSnapshot } | { ready: false; reason: string; blockingIds: string[] }
export type AttachmentDestination = { sessionId: string; turnId: string; messageId: string }
export type SavedAttachment = PreparedAttachment & AttachmentDestination & { draftAttachmentId: string }
export type AttachmentSendOutcome = { accepted: false } | ({ accepted: true } & AttachmentDestination)
export type AttachmentSettlement = { accepted: boolean; saved: SavedAttachment[] }

export type AttachmentState = {
  drafts: Record<string, DraftAttachment[]>
  saved: SavedAttachment[]
}

/** Stable key for a composer draft or a Session's independent draft. */
export function attachmentTargetKey(target: AttachmentTarget): string {
  return JSON.stringify([target.kind, target.id])
}

export interface AttachmentSource {
  /** Simulated selection choices supplied by the mock; never file contents read from disk. */
  readonly selectionChoices: AttachmentInput[]
  readonly selectionNotice: string
  read(): AttachmentState
  subscribe(listener: () => void): () => void
  draft(target: AttachmentTarget): DraftAttachment[]
  intake(target: AttachmentTarget, origin: AttachmentOrigin, inputs: AttachmentInput[]): string[]
  remove(target: AttachmentTarget, id: string): void
  retry(target: AttachmentTarget, id: string): void
  /** Capture ready attachments without modifying the draft or its text. */
  admit(target: AttachmentTarget): AttachmentAdmission
  /** Settle the captured send only after the caller knows whether it was accepted. */
  settleSend(snapshotId: string, outcome: AttachmentSendOutcome): AttachmentSettlement | undefined
  savedForMessage(destination: AttachmentDestination): SavedAttachment[]
}

export type AttachmentPreviewTarget =
  | { kind: 'draft'; target: AttachmentTarget; attachmentId: string }
  | { kind: 'message'; sessionId: string; itemId: string; attachmentId: string }
  | { kind: 'queue'; sessionId: string; queuedMessageId: string; attachmentId: string }

export type AttachmentDragEvent =
  { kind: 'enter' | 'leave'; id: number } | { kind: 'drop'; id: number; paths: string[] }

export type AttachmentIntakeResult = { ids: string[]; reason?: string }
export type PreparedNativeSend =
  { ready: true; attachmentIds: string[]; clientIds: string[] } | { ready: false; reason: string }

export interface NativeAttachmentSource {
  read(): AttachmentState
  subscribe(listener: () => void): () => void
  draft(target: AttachmentTarget): DraftAttachment[]
  pick(target: AttachmentTarget, isCurrent: () => boolean): Promise<AttachmentIntakeResult>
  paths(target: AttachmentTarget, origin: 'drop', paths: string[]): AttachmentIntakeResult
  files(target: AttachmentTarget, origin: 'drop' | 'paste', files: File[]): AttachmentIntakeResult
  listenDrag(listener: (event: AttachmentDragEvent) => void): Promise<() => void>
  remove(target: AttachmentTarget, id: string): Promise<void>
  retry(target: AttachmentTarget, id: string, isCurrent: () => boolean): Promise<void>
  removeSession(sessionId: string): void
  prepareSend(target: AttachmentTarget, clientIds: string[]): Promise<PreparedNativeSend>
  consume(target: AttachmentTarget, clientIds: string[]): void
  preview(source: AttachmentPreviewTarget): Promise<AttachmentSample>
}
