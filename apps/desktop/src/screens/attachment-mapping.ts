import type { DraftAttachment } from '@/app-source/attachment-source'
import type { MessageAttachment } from '@/generated/contracts'
import type { AttachmentView } from '@/components/composer/composer-view'
import type { AttachmentDetailView } from '@/components/attachments/attachment-view'
import { attachmentOriginLabel, attachmentSizeLabel, draftTypeLabel } from '@/components/attachments/attachment-wording'

export function attachmentChip(item: DraftAttachment): AttachmentView {
  return {
    id: item.id,
    name: item.name,
    kind: item.kind,
    status: item.status === 'preparing' ? 'pending' : item.status === 'error' ? 'unavailable' : 'ready',
    previewUrl: item.thumbnailUrl ?? item.preview?.imageDataUrl
  }
}
export function attachmentDetail(item: DraftAttachment): AttachmentDetailView {
  return {
    id: item.id,
    name: item.name,
    kind: item.kind,
    typeLabel: draftTypeLabel(item.type),
    sizeLabel: attachmentSizeLabel(item.size),
    originLabel: attachmentOriginLabel(item.origin),
    status: item.status,
    previewUrl: item.preview?.imageDataUrl,
    text: item.preview?.text,
    error: item.error,
    saved: false
  }
}
export function durableAttachmentDetail(item: MessageAttachment, kind: 'message' | 'queue'): AttachmentDetailView {
  return {
    id: item.id,
    name: item.name,
    kind: item.kind === 'image' ? 'image' : 'file',
    typeLabel: item.mimeType,
    sizeLabel: attachmentSizeLabel(item.sizeBytes),
    originLabel: attachmentOriginLabel(kind),
    status: 'ready',
    saved: kind === 'message'
  }
}
export function queuedAttachmentChip(item: MessageAttachment, previewUrl?: string): AttachmentView {
  return {
    id: item.id,
    name: item.name,
    kind: item.kind === 'image' ? 'image' : 'file',
    status: 'ready',
    ...(previewUrl ? { previewUrl } : {})
  }
}
