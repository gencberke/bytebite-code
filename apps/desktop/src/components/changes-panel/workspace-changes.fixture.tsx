import { defineFixture } from '@/fixtures/define-fixture'
import { ChangesPanel } from './changes-panel'
import type { ChangesState } from './changes-view'
import { workspaceFiles as files } from './changes-samples'

// Pending D-43 composites. The approved historical Turn/checkpoint fixtures stay intact.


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
