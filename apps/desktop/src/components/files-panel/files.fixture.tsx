// Pending GEN-250 composites (D-62): the Files tab, its tree, its viewer and the two layouts.
import { defineFixture } from '@/fixtures/define-fixture'
import { PanelFrame } from '@/fixtures/panel-frame'
import { PanelTabsDemo } from '@/components/side-panel/panel-tabs-demo'
import { panelTabs } from '@/components/side-panel/panel-tabs-samples'
import {
  binaryFile,
  deepRows,
  deletedFile,
  failedFile,
  imageFile,
  largeFile,
  lineFile,
  loadingFile,
  markdownPreview,
  markdownSource,
  outsideFile,
  systemEditorFile,
  textFile,
  treeRows,
  unwrappedFile
} from './files-samples'
import { FilesTab } from './files-tab'
import type { FileTreeState, FileViewerView } from './files-view'

const ignore = () => undefined
const ready: FileTreeState = { kind: 'ready', rows: treeRows }

function Files({
  width = 480,
  layout = 'drill-in',
  tree = ready,
  file
}: {
  width?: 320 | 480 | 800
  layout?: 'drill-in' | 'split'
  tree?: FileTreeState
  file?: FileViewerView
}) {
  return (
    <PanelFrame width={width}>
      <PanelTabsDemo
        tab="files"
        tabs={panelTabs}
        compact={width === 320}
        files={
          <FilesTab
            layout={layout}
            wide={width >= 720}
            rootName="sphyrna-v2"
            tree={tree}
            file={file}
            compact={width === 320}
            onBack={ignore}
            onRefresh={ignore}
            onCollapseAll={ignore}
          />
        }
      />
    </PanelFrame>
  )
}

// The tree.

/** Open and closed folders, the selected file, a loading folder, a failed one with Retry, ignored entries, change marks and a long name. */
export const tree = defineFixture({ render: () => <Files /> })
export const treeDeep = defineFixture({ render: () => <Files tree={{ kind: 'ready', rows: deepRows }} /> })
export const treeNarrowest = defineFixture({ render: () => <Files width={320} /> })
export const treeLoading = defineFixture({ render: () => <Files tree={{ kind: 'loading' }} /> })
export const treeEmpty = defineFixture({ render: () => <Files tree={{ kind: 'empty' }} /> })
export const treeFailed = defineFixture({
  render: () => <Files tree={{ kind: 'error', message: 'Could not read the workspace folder.' }} />
})

// The viewer, as a file link in chat opens it.

/** Opened at lines 18–20. */
export const fileAtRange = defineFixture({ render: () => <Files file={textFile} /> })
export const fileAtLine = defineFixture({ render: () => <Files file={lineFile} /> })
export const fileUnwrapped = defineFixture({ render: () => <Files file={unwrappedFile} /> })
export const fileNarrowest = defineFixture({ render: () => <Files width={320} file={textFile} /> })
/** The editor setting is System: the action names the default app. */
export const fileSystemEditor = defineFixture({ render: () => <Files file={systemEditorFile} /> })
export const fileLarge = defineFixture({ render: () => <Files file={largeFile} /> })
export const fileLoading = defineFixture({ render: () => <Files file={loadingFile} /> })
export const fileDeleted = defineFixture({ render: () => <Files file={deletedFile} /> })
export const fileBinary = defineFixture({ render: () => <Files file={binaryFile} /> })
export const fileOutsideWorkspace = defineFixture({ render: () => <Files file={outsideFile} /> })
export const fileReadFailed = defineFixture({ render: () => <Files file={failedFile} /> })
export const fileImage = defineFixture({ render: () => <Files file={imageFile} /> })
export const fileMarkdownPreview = defineFixture({ render: () => <Files file={markdownPreview} /> })
export const fileMarkdownSource = defineFixture({ render: () => <Files file={markdownSource} /> })

// The two layouts (item 4), each at the default 480 px and a wide 800 px.

export const drillInTree480 = defineFixture({ render: () => <Files /> })
export const drillInFile480 = defineFixture({ render: () => <Files file={textFile} /> })
export const drillInTree800 = defineFixture({ render: () => <Files width={800} /> })
export const drillInFile800 = defineFixture({ render: () => <Files width={800} file={textFile} /> })
/** Below 720 px the split layout is drill-in. */
export const splitFile480 = defineFixture({ render: () => <Files layout="split" file={textFile} /> })
export const splitFile800 = defineFixture({ render: () => <Files layout="split" width={800} file={textFile} /> })
export const splitNoFile800 = defineFixture({ render: () => <Files layout="split" width={800} /> })
