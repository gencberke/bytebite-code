import { PanelTabsDemo } from '@/components/side-panel/panel-tabs-demo'
import { defineFixture } from '@/fixtures/define-fixture'
import { PanelFrame } from '@/fixtures/panel-frame'
import type { ChangesState } from './changes-view'
import { DiffCommentEditor } from './diff-comment-editor'
import { workspaceFiles as files } from './changes-samples'

// The workspace's current changes (D-43), as the app shows them: the Changes tab of the side panel
// (GEN-253), with Refresh in the tab bar.
const fixture = (state: ChangesState) =>
  defineFixture({
    render: () => (
      <PanelFrame width={480}>
        <PanelTabsDemo current="changes" changes={state} />
      </PanelFrame>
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

export const lineComment = defineFixture({
  render: () => (
    <DiffCommentEditor
      file={files.find(file => file.id === 'staged:same.txt')!}
      changed={false}
      add={() => true}
      close={() => undefined}
    />
  )
})
