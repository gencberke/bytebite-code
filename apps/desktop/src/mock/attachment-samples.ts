import type { AttachmentInput } from '../app-source/attachment-source'

// Static, in-memory mock files. No selected file's contents are opened.
const image = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360" viewBox="0 0 640 360"><rect width="640" height="360" fill="white"/><rect x="16" y="16" width="152" height="328" rx="12" fill="whitesmoke" stroke="silver"/><rect x="188" y="16" width="436" height="328" rx="12" fill="white" stroke="silver"/><text x="32" y="52" font-family="sans-serif" font-size="16" fill="black">Project notes</text><text x="208" y="52" font-family="sans-serif" font-size="16" fill="black">Mock attachment preview</text><path d="M208 88h360M208 112h288M208 136h320" stroke="silver" stroke-width="8"/><rect x="208" y="268" width="396" height="56" rx="10" fill="whitesmoke" stroke="silver"/></svg>')}`

export const mockAttachmentChoices: AttachmentInput[] = [
  { name: 'sidebar.png', type: 'image/png', size: 24576, sample: { imageDataUrl: image } },
  {
    name: 'notes.md',
    type: 'text/markdown',
    size: 320,
    sample: {
      text: '# Project notes\n\nKeep the existing sidebar and conversation style.\nVerify light and dark themes before delivery.'
    }
  },
  {
    name: 'request.pdf',
    type: 'application/pdf',
    size: 8192,
    sample: {
      text: 'Simulated extracted document text\n\nReview the current project, propose the smallest change, and verify the resulting behavior.'
    }
  },
  {
    name: 'brief.docx',
    type: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
    size: 12288,
    sample: {
      text: 'Simulated extracted document text\n\nThe Session must preserve the original attachment and its prepared text across navigation.'
    }
  },
  {
    name: 'unreadable.txt',
    type: 'text/plain',
    size: 128,
    profile: 'unreadable',
    sample: { text: 'This mock file becomes readable after a retry with the Ready scenario.' }
  },
  { name: 'scan.pdf', type: 'application/pdf', size: 16384, profile: 'scanned-document' },
  { name: 'archive.zip', type: 'application/zip', size: 2048, profile: 'unsupported' }
]
