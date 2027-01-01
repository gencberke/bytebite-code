// DRAFT, not approved (owner asked for it on 2027-01-01): the Files tab without Changes beside it.
// Each file type is shown as what it is, a file marks its own uncommitted lines, and a comment is
// written where the lines are. Nothing in the app does this yet. Delete when it is built.
import type { ReactNode } from 'react'
import icon from '../../../src-tauri/icons/icon.png'
import { PanelTabs } from '@/components/side-panel/panel-tabs'
import { fileTab, filesTab } from '@/components/side-panel/panel-tabs-samples'
import { defineFixture } from '@/fixtures/define-fixture'
import { PanelFrame } from '@/fixtures/panel-frame'
import { ChangedFilesDraft } from './changed-files-draft'
import { FileReader, type ReaderFileView } from './file-reader-draft'
import { codeFile, markdownFile, pdfFile, tableFile } from './reader-samples-draft'

const ignore = () => undefined

function Panel({ path, width = 480, children }: { path?: string; width?: 320 | 480 | 800; children: ReactNode }) {
  const tab = path ? fileTab(path) : filesTab
  return (
    <PanelFrame width={width}>
      <PanelTabs
        tabs={path ? [filesTab, tab] : [filesTab]}
        currentId={tab.id}
        onSelect={ignore}
        onCloseTab={ignore}
        onNewTab={ignore}
        onClosePanel={ignore}
      >
        {children}
      </PanelTabs>
    </PanelFrame>
  )
}

const imageFile: ReaderFileView = {
  kind: 'image',
  path: 'apps/desktop/src-tauri/icons/icon.png',
  detail: 'PNG, 1,024 × 1,024, 214 KB',
  picture: <img src={icon} alt="ByteBite Code icon" className="max-h-full max-w-full object-contain" />
}

const open = (file: ReaderFileView, options: Partial<Parameters<typeof FileReader>[0]> = {}, width?: 320 | 480 | 800) =>
  defineFixture({
    render: () => (
      <Panel path={file.path} width={width}>
        <FileReader file={file} {...options} />
      </Panel>
    )
  })

export const code = open(codeFile, {}, 800)
export const codeWithChanges = open(codeFile, { initialShowChanges: true }, 800)
export const codeDefaultWidth = open(codeFile, { initialShowChanges: true })
export const codeNarrowest = open(codeFile, {}, 320)
export const commentOnLines = open(
  codeFile,
  {
    initialShowChanges: true,
    comment: { from: 14, to: 14, text: 'Keep the old form here, setOrClear hides the default.' }
  },
  800
)
export const markdown = open(markdownFile, {}, 800)
export const markdownDefaultWidth = open(markdownFile)
export const markdownSource = open(markdownFile, { initialSource: true })
export const pdf = open(pdfFile)
export const table = open(tableFile, {}, 800)
export const image = open(imageFile)

/** Files with everything in it, then only what is not committed yet. */
export const tree = defineFixture({
  render: () => (
    <Panel>
      <ChangedFilesDraft />
    </Panel>
  )
})
export const onlyChanged = defineFixture({
  render: () => (
    <Panel>
      <ChangedFilesDraft initialOnlyChanged />
    </Panel>
  )
})
