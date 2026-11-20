import type { AttachmentInput, DraftAttachment, SavedAttachment } from '@/app-source/attachment-source'
import type { MessageAttachment } from '@/generated/contracts'
import type { AttachmentView } from '@/components/composer/composer-view'
import type { AttachmentChoiceView, AttachmentDetailView } from '@/components/attachments/attachment-view'

function sizeLabel(bytes: number) {
  return bytes < 1024
    ? `${bytes} B`
    : bytes < 1024 * 1024
      ? `${Math.round(bytes / 1024)} KB`
      : `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}
export function attachmentChip(item: DraftAttachment): AttachmentView {
  return {
    id: item.id,
    name: item.name,
    kind: item.kind,
    status: item.status === 'preparing' ? 'pending' : item.status === 'error' ? 'unavailable' : 'ready',
    previewUrl: item.preview?.imageDataUrl
  }
}
export function attachmentDetail(item: DraftAttachment | SavedAttachment, simulated = true): AttachmentDetailView {
  return {
    id: item.id,
    name: item.name,
    kind: item.kind,
    typeLabel: item.type || 'File',
    sizeLabel: sizeLabel(item.size),
    originLabel: item.origin === 'drop' ? 'Dropped file' : item.origin === 'paste' ? 'Pasted file' : 'Selected file',
    status: item.status,
    previewUrl: item.preview?.imageDataUrl,
    text: item.preview?.text,
    error: item.error,
    saved: 'messageId' in item,
    previewNotice: simulated
      ? 'Simulated preview. Original file metadata is preserved; no local file is opened.'
      : undefined
  }
}
export function durableAttachmentDetail(item: MessageAttachment, kind: 'message' | 'queue'): AttachmentDetailView {
  return {
    id: item.id,
    name: item.name,
    kind: item.kind === 'image' ? 'image' : 'file',
    typeLabel: item.mimeType,
    sizeLabel: sizeLabel(item.sizeBytes),
    originLabel: kind === 'queue' ? 'Queued attachment' : 'Sent attachment',
    status: 'ready',
    saved: kind === 'message'
  }
}
export function queuedAttachmentChip(item: MessageAttachment): AttachmentView {
  return {
    id: item.id,
    name: item.name,
    kind: item.kind === 'image' ? 'image' : 'file',
    status: 'ready'
  }
}
export function attachmentChoice(item: AttachmentInput, index: number): AttachmentChoiceView {
  return {
    id: String(index),
    name: item.name,
    detail: `${item.type || 'File'} · ${sizeLabel(item.size)}`,
    kind: item.type.startsWith('image/') ? 'image' : 'file'
  }
}
