import type { MessageAttachment, SessionAttachmentPage } from '../generated/contracts'

export type AttachmentTarget = { kind: 'draft' | 'session'; id: string }
export type AttachmentOrigin = 'select' | 'drop' | 'paste'
export type AttachmentSample = { imageDataUrl?: string; text?: string }
export type DraftAttachment = {
  id: string
  origin: AttachmentOrigin
  name: string
  type: string
  size: number
  kind: 'image' | 'file'
  status: 'preparing' | 'ready' | 'error'
  preview?: AttachmentSample
  /** A small picture of a ready image, released when the attachment leaves the draft. Absent: the icon shows. */
  thumbnailUrl?: string
  error?: string
}

export type AttachmentState = {
  drafts: Record<string, DraftAttachment[]>
}

/** Stable key for a composer draft or a Session's independent draft. */
export function attachmentTargetKey(target: AttachmentTarget): string {
  return JSON.stringify([target.kind, target.id])
}

export type AttachmentPreviewTarget =
  | { kind: 'draft'; target: AttachmentTarget; attachmentId: string }
  | { kind: 'message'; sessionId: string; itemId: string; attachmentId: string }
  | { kind: 'queue'; sessionId: string; queuedMessageId: string; attachmentId: string }

export type AttachmentDragEvent =
  { kind: 'enter' | 'leave'; id: number } | { kind: 'drop'; id: number; paths: string[] }

/** Only the main desktop window can take a file from a native drop. */
export interface AttachmentDrops {
  listenDrag(listener: (event: AttachmentDragEvent) => void): Promise<() => void>
  take(dragId: number, index: number, remainingBytes: number): Promise<ArrayBuffer>
}

export type AttachmentIntakeResult = { ids: string[]; reason?: string }
export type PreparedNativeSend =
  { ready: true; attachmentIds: string[]; clientIds: string[] } | { ready: false; reason: string }

export interface NativeAttachmentSource {
  read(): AttachmentState
  subscribe(listener: () => void): () => void
  draft(target: AttachmentTarget): DraftAttachment[]
  pick(target: AttachmentTarget, isCurrent: () => boolean): Promise<AttachmentIntakeResult>
  paths(target: AttachmentTarget, origin: 'drop', paths: string[], dragId?: number): AttachmentIntakeResult
  files(target: AttachmentTarget, origin: 'drop' | 'paste', files: File[]): AttachmentIntakeResult
  listenDrag(listener: (event: AttachmentDragEvent) => void): Promise<() => void>
  remove(target: AttachmentTarget, id: string): Promise<void>
  retry(target: AttachmentTarget, id: string, isCurrent: () => boolean): Promise<void>
  removeSession(sessionId: string): void
  prepareSend(target: AttachmentTarget, clientIds: string[]): Promise<PreparedNativeSend>
  restoreForkFiles?(target: AttachmentTarget, ids: string[], itemId: string): Promise<void>
  /** Adds copies of a saved message's files to its Session's draft. */
  restoreSent(sessionId: string, itemId: string, attachments: MessageAttachment[]): void
  /** Copies a saved message's files for a Send that leaves the draft alone; all or none. */
  copySent(sessionId: string, itemId: string, attachments: MessageAttachment[]): Promise<string[]>
  /** Releases copies that no message took. */
  discardCopies(sessionId: string, attachmentIds: string[]): Promise<void>
  consume(target: AttachmentTarget, clientIds: string[]): void
  listSent(sessionId: string, offset: number): Promise<SessionAttachmentPage>
  preview(source: AttachmentPreviewTarget): Promise<AttachmentSample>
  /**
   * The square thumbnail of a queued image, asked for on first read and published when
   * made. Absent until then, and when it cannot be made: the icon shows.
   */
  savedThumbnail?(source: Extract<AttachmentPreviewTarget, { kind: 'queue' }>): string | undefined
  /** Keep an uncropped thumbnail while the message is visible. Dispose when it leaves the view. */
  messageThumbnail(
    source: Extract<AttachmentPreviewTarget, { kind: 'message' }>,
    show: (url: string) => void
  ): () => void
}
