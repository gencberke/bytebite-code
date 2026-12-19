import type { ChangedFileView } from './changes-view'

export const workspacePatch = (before: string, after: string) =>
  `--- a/same.txt\n+++ b/same.txt\n@@ -1 +1 @@\n-${before}\n+${after}\n`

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

export const stagedComment = {
  path: 'same.txt',
  layer: 'staged',
  sectionIndex: 0,
  label: '+1',
  diff: '@@ -0,0 +1,1 @@\n+staged',
  comment: 'Why was this changed?'
}
