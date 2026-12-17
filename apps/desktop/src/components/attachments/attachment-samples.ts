import icon from '@/fixtures/assets/akinti-ClearDark.png'
import type { AttachmentChoiceView, AttachmentDetailView, EditorAttemptView } from './attachment-view'

export const documentAttachment: AttachmentDetailView = {
  id: 'notes',
  name: 'request.pdf',
  kind: 'file',
  typeLabel: 'application/pdf',
  sizeLabel: '8 KB',
  originLabel: 'Selected file',
  status: 'ready',
  text: 'Prepared document text\n\nReview the current project, propose the smallest change, and verify the resulting behavior.',
  previewNotice: 'Simulated preview. Original file metadata is preserved; no local file is opened.'
}
export const failedAttachment: AttachmentDetailView = {
  ...documentAttachment,
  id: 'failed',
  name: 'unreadable.txt',
  typeLabel: 'text/plain',
  status: 'error',
  text: undefined,
  error: 'This attachment could not be read. Retry or remove it.'
}
export const attachmentChoices: AttachmentChoiceView[] = [
  { id: 'image', name: 'sidebar.png', kind: 'image', detail: 'image/png · 24 KB' },
  { id: 'notes', name: 'notes.md', kind: 'file', detail: 'text/markdown · 320 B' },
  { id: 'request', name: 'request.pdf', kind: 'file', detail: 'application/pdf · 8 KB' }
]
export const failedEditor: EditorAttemptView = {
  status: 'error',
  editor: 'Cursor',
  target: '/mock/ledger-api/README.md:3:2',
  error: 'The selected editor is unavailable in the mock. Retry or choose another editor.'
}

export const sentImage: AttachmentDetailView = {
  id: 'reference',
  name: 'reference.png',
  kind: 'image',
  typeLabel: 'image/png',
  sizeLabel: '194 B',
  originLabel: 'Sent message',
  status: 'ready',
  saved: true,
  previewUrl:
    'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAGAAAABACAIAAABqVuVZAAAAiUlEQVR4nO3QMQ2AQADAwLeEFFZmRkSgAEkYwgQOnpEOl1RAc2NZT00avx/EAwQIECBA4QABAgQIUDhAgAABAhQOECBAgACFG8+9axIgQIAAAQoHCBAgQIDCAQIECBCgcIAAAQIEKBygL6DtOjQJECBAgACFAwQIECBA4QABAgQIUDhAgAAB+rMXbPQzzpETn4EAAAAASUVORK5CYII='
}

export const replyIcon = { src: icon, alt: 'App icon', name: 'app icon.png', width: 256, height: 256 }
