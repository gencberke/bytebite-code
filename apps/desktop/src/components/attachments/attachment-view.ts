export type AttachmentDetailView = {
  id: string
  name: string
  kind: 'image' | 'file'
  typeLabel: string
  sizeLabel: string
  originLabel: string
  status: 'preparing' | 'ready' | 'error'
  previewUrl?: string
  text?: string
  error?: string
  saved?: boolean
  previewNotice?: string
}
export type AttachmentChoiceView = { id: string; name: string; detail: string; kind: 'image' | 'file' }
export type EditorAttemptView = {
  status: 'pending' | 'success' | 'error'
  editor?: string
  target: string
  notice?: string
  error?: string
}
