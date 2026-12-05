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

export const workspacePatch = (before: string, after: string) => `--- a/same.txt\n+++ b/same.txt\n@@ -1 +1 @@\n-${before}\n+${after}\n`

/** Current uncommitted changes in a workspace (D-43): every layer and preview limit once. */
export const workspaceFiles: ChangedFileView[] = [
  {
    path: 'binary.bin',
    layer: 'untracked',
    layerLabel: 'Untracked',
    change: 'added',
    hunks: [],
    additions: 0,
    deletions: 0,
    availability: 'binary'
  },
  {
    path: 'deleted.txt',
    layer: 'unstaged',
    layerLabel: 'Unstaged',
    change: 'deleted',
    hunks: [],
    additions: 0,
    deletions: 1,
    patch: '--- a/deleted.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-deleted original\n'
  },
  {
    path: 'large.txt',
    layer: 'untracked',
    layerLabel: 'Untracked',
    change: 'added',
    hunks: [],
    additions: 0,
    deletions: 0,
    availability: 'large',
    previewMessage: 'This file exceeds the preview limit.'
  },
  {
    path: 'new.txt',
    layer: 'untracked',
    layerLabel: 'Untracked',
    change: 'added',
    hunks: [],
    additions: 1,
    deletions: 0,
    patch: '--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1 @@\n+A new workspace file.\n'
  },
  {
    path: 'same.txt',
    layer: 'staged',
    layerLabel: 'Staged',
    change: 'modified',
    hunks: [],
    additions: 1,
    deletions: 1,
    patch: workspacePatch('original', 'staged')
  },
  {
    path: 'same.txt',
    layer: 'unstaged',
    layerLabel: 'Unstaged',
    change: 'modified',
    hunks: [],
    additions: 1,
    deletions: 1,
    patch: workspacePatch('staged', 'original')
  }
].map((file) => ({ ...file, id: `${file.layer}:${file.path}` })) as ChangedFileView[]
