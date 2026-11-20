import { defineFixture } from '@/fixtures/define-fixture'
import { ChangesPanel } from './changes-panel'
import type { ChangedFileView, ChangesState } from './changes-view'

// Pending D-43 composites. The approved historical Turn/checkpoint fixtures stay intact.
const patch = (before: string, after: string) => `--- a/same.txt\n+++ b/same.txt\n@@ -1 +1 @@\n-${before}\n+${after}\n`

const files: ChangedFileView[] = [
  {
    path: 'binary.bin',
    layer: 'untracked',
    layerLabel: 'New file',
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
    layerLabel: 'New file',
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
    layerLabel: 'New file',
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
    patch: patch('original', 'staged')
  },
  {
    path: 'same.txt',
    layer: 'unstaged',
    layerLabel: 'Unstaged',
    change: 'modified',
    hunks: [],
    additions: 1,
    deletions: 1,
    patch: patch('staged', 'original')
  }
].map((file) => ({ ...file, id: `${file.layer}:${file.path}` })) as ChangedFileView[]

const fixture = (state: ChangesState) =>
  defineFixture({
    render: () => (
      <div className="flex h-160 w-120 flex-col rounded-xl border bg-panel text-foreground">
        <ChangesPanel
          workspace
          state={state}
          onClose={() => undefined}
          onRefresh={() => undefined}
          onRetry={() => undefined}
        />
      </div>
    )
  })

export const currentChanges = fixture({ kind: 'ready', files })
export const trackedTypeChange = fixture({
  kind: 'ready',
  files: [
    {
      id: 'staged:tracked-type.txt',
      path: 'tracked-type.txt',
      layer: 'staged',
      layerLabel: 'Staged',
      change: 'modified',
      hunks: [],
      additions: 1,
      deletions: 1,
      patch: `diff --git a/tracked-type.txt b/tracked-type.txt
deleted file mode 100644
index cf29874..0000000
--- a/tracked-type.txt
+++ /dev/null
@@ -1 +0,0 @@
-regular file before
diff --git a/tracked-type.txt b/tracked-type.txt
new file mode 120000
index 0000000..73f2c3e
--- /dev/null
+++ b/tracked-type.txt
@@ -0,0 +1 @@
+new-target.txt
\\ No newline at end of file
`
    }
  ]
})
export const currentClean = fixture({ kind: 'ready', files: [] })
export const currentNoGit = fixture({ kind: 'no-git' })
export const currentLoading = fixture({ kind: 'loading' })
export const currentUnavailable = fixture({ kind: 'unavailable', message: 'Workspace folder is unavailable.' })
export const currentError = fixture({ kind: 'error', message: 'Git preview timed out. Refresh to try again.' })
