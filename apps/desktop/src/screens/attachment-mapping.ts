import type { AttachmentInput, DraftAttachment, EditorAttempt, SavedAttachment } from '@/app-source/attachment-source'
import type { AttachmentView } from '@/components/composer/composer-view'
import type {
  AttachmentChoiceView,
  AttachmentDetailView,
  EditorAttemptView
} from '@/components/attachments/attachment-view'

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
export function attachmentDetail(item: DraftAttachment | SavedAttachment): AttachmentDetailView {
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
    previewNotice: 'Simulated preview. Original file metadata is preserved; no local file is opened.'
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
export function editorAttempt(attempt: EditorAttempt): EditorAttemptView {
  return {
    status: attempt.status,
    editor: attempt.editor === 'vscode' ? 'VS Code' : attempt.editor === 'cursor' ? 'Cursor' : 'System editor',
    target: `${attempt.target.path}${attempt.target.line ? `:${attempt.target.line}` : ''}${attempt.target.column ? `:${attempt.target.column}` : ''}`,
    error: attempt.error
  }
}
