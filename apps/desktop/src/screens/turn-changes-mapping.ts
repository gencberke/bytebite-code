import { attachmentSizeLabel } from '@/components/attachments/attachment-wording'
import type { TurnFileView } from '@/components/session-timeline/turn-files'
import type { TurnChangesLineView } from '@/components/session-timeline/turn-changes-line'
import type { TurnChanges } from '@/generated/contracts'

export function turnChangesView(changes?: TurnChanges): TurnChangesLineView | undefined {
  if (changes?.status !== 'measured' || changes.fileCount === 0 || !changes.kind) return undefined
  const { fileCount, additions, deletions, kind, singlePath } = changes
  return { fileCount, additions, deletions, kind, singlePath }
}

const fileTypes: [RegExp, string][] = [
  [/^pdf$/, 'PDF'],
  [/^docx$/, 'Word'],
  [/^pptx$/, 'PowerPoint'],
  [/^xlsx$/, 'Excel'],
  [/^(csv|tsv)$/, 'Table'],
  [/^(png|apng|jpe?g|gif|webp|svg)$/, 'Image'],
  [/^(mp4|mov|m4v|webm|ogv)$/, 'Video'],
  [/^(mp3|m4a|wav|flac|ogg|opus|aac)$/, 'Audio']
]

export function turnFilesView(changes?: TurnChanges): TurnFileView[] {
  if (changes?.status !== 'measured') return []
  return (changes.files ?? []).map(({ path, size }) => {
    const extension = path.split('.').at(-1)?.toLowerCase() ?? ''
    const type = fileTypes.find(([pattern]) => pattern.test(extension))?.[1] ?? 'File'
    return { path, detail: `${type} · ${attachmentSizeLabel(size)}` }
  })
}
