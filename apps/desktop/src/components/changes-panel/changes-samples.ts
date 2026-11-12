import { createdFile, editedFile, manyFiles } from '@/components/session-timeline/diff-samples'
import type { ChangeScopeView, ChangedFileView } from './changes-view'

export const scopes: ChangeScopeView[] = [
  { id: 'all', label: 'All changes', detail: '2 turns' },
  { id: 'turn-2', label: 'Turn 2', detail: '2:14 PM', revertible: true },
  { id: 'turn-1', label: 'Turn 1', detail: '2:02 PM', revertible: true }
]

const lockfile: ChangedFileView = {
  path: 'pnpm-lock.yaml',
  change: 'modified',
  additions: 1840,
  deletions: 312,
  hunks: [],
  tooLarge: true
}

export const filesByScope: Record<string, ChangedFileView[]> = {
  all: [...manyFiles, lockfile],
  'turn-2': [editedFile, createdFile, lockfile],
  'turn-1': manyFiles.slice(2)
}
