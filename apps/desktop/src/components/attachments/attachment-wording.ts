// How attachment details word a file's type, size and origin. Screens pass the facts; the words
// stay with the attachment components.

/** A draft attachment's origin, or the durable list a saved one belongs to. */
export type AttachmentOriginKind = 'select' | 'drop' | 'paste' | 'queue' | 'message'

/** A draft without a reported type reads as a plain file. */
export function draftTypeLabel(type: string) {
  return type || 'File'
}

export function attachmentSizeLabel(bytes: number) {
  return bytes < 1024
    ? `${bytes} B`
    : bytes < 1024 * 1024
      ? `${Math.round(bytes / 1024)} KB`
      : `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

export function attachmentOriginLabel(origin: AttachmentOriginKind) {
  switch (origin) {
    case 'queue':
      return 'Queued attachment'
    case 'message':
      return 'Sent attachment'
    case 'drop':
      return 'Dropped file'
    case 'paste':
      return 'Pasted file'
    default:
      return 'Selected file'
  }
}

/** The retry action of a saved attachment's preview, read again from disk. */
export const previewRetryLabel = 'Retry preview'
