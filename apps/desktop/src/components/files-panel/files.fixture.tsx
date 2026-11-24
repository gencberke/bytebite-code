// Pending GEN-250 composites (D-62): the Files tab's tree, and a file opened in its own tab. A
// file opens from the tree, a file link in the conversation or Changes; the tree keeps its tab.
import { defineFixture } from '@/fixtures/define-fixture'
import { PanelFrame } from '@/fixtures/panel-frame'
import { PanelTabsDemo } from '@/components/side-panel/panel-tabs-demo'
import { changesTab, fileTab, filesTab } from '@/components/side-panel/panel-tabs-samples'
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
  wrappedFile
} from './files-samples'
import type { FileTreeState, FileViewerView } from './files-view'

function Tree({ tree = { kind: 'ready', rows: treeRows }, width = 480 }: { tree?: FileTreeState; width?: 320 | 480 }) {
  return (
    <PanelFrame width={width}>
      <PanelTabsDemo tabs={[changesTab, filesTab]} current="files" tree={tree} />
    </PanelFrame>
  )
}

function File({ file, width = 480 }: { file: FileViewerView; width?: 320 | 480 }) {
  const tab = fileTab(file.path)
  return (
    <PanelFrame width={width}>
      <PanelTabsDemo tabs={[changesTab, filesTab, tab]} current={tab.id} file={file} />
    </PanelFrame>
  )
}

// The tree.

/** Open and closed folders, the current file, a loading folder, a failed one with Retry, ignored entries, change letters and a long name. */
export const tree = defineFixture({ render: () => <Tree /> })
export const treeDeep = defineFixture({ render: () => <Tree tree={{ kind: 'ready', rows: deepRows }} /> })
export const treeNarrowest = defineFixture({ render: () => <Tree width={320} /> })
export const treeLoading = defineFixture({ render: () => <Tree tree={{ kind: 'loading' }} /> })
export const treeEmpty = defineFixture({ render: () => <Tree tree={{ kind: 'empty' }} /> })
export const treeFailed = defineFixture({
  render: () => <Tree tree={{ kind: 'error', message: 'Could not read the workspace folder.' }} />
})

// A file in its own tab, as a file link in the conversation opens it.

/** Opened at lines 18–20; lines do not wrap and scroll sideways. */
export const fileAtRange = defineFixture({ render: () => <File file={textFile} /> })
export const fileAtLine = defineFixture({ render: () => <File file={lineFile} /> })
export const fileWrapped = defineFixture({ render: () => <File file={wrappedFile} /> })
export const fileNarrowest = defineFixture({ render: () => <File width={320} file={textFile} /> })
/** The editor setting is System: Open names the default app in its tooltip. */
export const fileSystemEditor = defineFixture({ render: () => <File file={systemEditorFile} /> })
export const fileLarge = defineFixture({ render: () => <File file={largeFile} /> })
export const fileLoading = defineFixture({ render: () => <File file={loadingFile} /> })
export const fileDeleted = defineFixture({ render: () => <File file={deletedFile} /> })
export const fileBinary = defineFixture({ render: () => <File file={binaryFile} /> })
export const fileOutsideWorkspace = defineFixture({ render: () => <File file={outsideFile} /> })
export const fileReadFailed = defineFixture({ render: () => <File file={failedFile} /> })
export const fileImage = defineFixture({ render: () => <File file={imageFile} /> })
export const fileMarkdownPreview = defineFixture({ render: () => <File file={markdownPreview} /> })
export const fileMarkdownSource = defineFixture({ render: () => <File file={markdownSource} /> })
