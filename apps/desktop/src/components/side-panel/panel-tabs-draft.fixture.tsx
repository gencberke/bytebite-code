// APPROVED (D-113): see panel-tabs-draft.tsx.
import type { ReactNode } from 'react'
import { ChangedFilesDraft } from '@/components/files-panel/changed-files-draft'
import { FileReader } from '@/components/files-panel/file-reader-draft'
import { codeFile, markdownFile } from '@/components/files-panel/reader-samples-draft'
import { defineFixture } from '@/fixtures/define-fixture'
import { PanelFrame } from '@/fixtures/panel-frame'
import { PanelTabs } from './panel-tabs'
import { PanelTabsDraft, type DraftFile } from './panel-tabs-draft'
import { fileTab, filesTab } from './panel-tabs-samples'

const ignore = () => undefined
const code = codeFile.path
const spec = markdownFile.path
const source = 'apps/desktop/src/app-source/appearance-source.ts'
const colors = 'apps/desktop/src/lib/color-theme.ts'
const engine = 'crates/bytebite-code-engine/src/draft.rs'
const styles = 'apps/desktop/src/styles/main.css'
const manifest = 'apps/desktop/package.json'
/** What a few minutes of following an agent's links leaves open today. */
const visited = [spec, source, code, colors, engine, styles, manifest]
const kept: DraftFile[] = [{ path: spec }, { path: code }]
const many: DraftFile[] = visited.map((path) => (path === manifest ? { path, preview: true } : { path }))

const content = (current: string) =>
  current === 'files' ? <ChangedFilesDraft /> : <FileReader file={current === spec ? markdownFile : codeFile} />

/** The app's strip as it is, with its own state left out. */
function Today({ children }: { children?: ReactNode }) {
  return (
    <PanelTabs
      tabs={[
        filesTab,
        { id: 'subagents', kind: 'subagent', title: 'Subagents' },
        { id: 'side-chat', kind: 'side-chat', title: 'Side chat' },
        ...visited.map(fileTab)
      ]}
      currentId={code}
      onSelect={ignore}
      onCloseTab={ignore}
      onMoveTab={ignore}
      onNewTab={ignore}
      onClosePanel={ignore}
    >
      {children}
    </PanelTabs>
  )
}

function Labelled({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <h3 className="text-xs text-muted-foreground">{name}</h3>
      {children}
    </div>
  )
}

/** Only the strip, for steps that differ in nothing else. */
function Strip({ children }: { children: ReactNode }) {
  return <div className="flex h-bar w-120 flex-col overflow-hidden rounded-lg bg-panel text-foreground">{children}</div>
}

/** The same seven files read in a row. The user kept two of them. */
export const comparison = defineFixture({
  render: () => (
    <div className="flex gap-6">
      <Labelled name="Today">
        <PanelFrame width={480}>
          <Today>{content(code)}</Today>
        </PanelFrame>
      </Labelled>
      <Labelled name="Proposed">
        <PanelFrame width={480}>
          <PanelTabsDraft
            openTools={['files', 'subagents', 'side-chat']}
            files={[...kept, { path: manifest, preview: true }]}
            current={code}
          >
            {content}
          </PanelTabsDraft>
        </PanelFrame>
      </Labelled>
    </div>
  )
})

/** A link opens its file in the preview tab, and the next link takes that tab. */
export const previewSteps = defineFixture({
  render: () => (
    <div className="flex flex-col gap-4">
      <Labelled name="1. A link or a click in Files opens draft.rs as a preview, in italics">
        <Strip>
          <PanelTabsDraft files={[...kept, { path: engine, preview: true }]} current={engine} />
        </Strip>
      </Labelled>
      <Labelled name="2. The next link takes the same tab">
        <Strip>
          <PanelTabsDraft files={[...kept, { path: colors, preview: true }]} current={colors} />
        </Strip>
      </Labelled>
      <Labelled name="3. A double-click on the tab, or a line comment, keeps it">
        <Strip>
          <PanelTabsDraft files={[...kept, { path: colors }]} current={colors} />
        </Strip>
      </Labelled>
    </div>
  )
})

const panel = (props: Partial<Parameters<typeof PanelTabsDraft>[0]>, width: 320 | 480 = 480) =>
  defineFixture({
    render: () => (
      <PanelFrame width={width}>
        <PanelTabsDraft openTools={['files', 'subagents', 'side-chat']} files={many} current={code} {...props}>
          {content}
        </PanelTabsDraft>
      </PanelFrame>
    )
  })

/** Seven files kept on purpose: the list finds and closes them. */
export const openList = panel({ initialListOpen: true })
export const tabMenu = panel({
  files: [{ path: spec }, { path: code, preview: true }, { path: styles }],
  initialMenuOn: code
})
/** A tool is current: its mark alone carries the state. */
export const filesCurrent = panel({ files: kept, current: 'files' })
export const narrowest = panel({ files: [...kept, { path: manifest, preview: true }] }, 320)
