import type { ReactNode } from 'react'
import { SessionTabsDemo } from '@/components/session-tabs/session-tabs-demo'
import { defineFixture } from '@/fixtures/define-fixture'
import { PanelFrame } from '@/fixtures/panel-frame'
import { PanelOpenPage } from './panel-open-page'
import { PanelTabsDemo } from './panel-tabs-demo'
import {
  changesTab,
  cleanOpenItems,
  filesTab,
  manyTabs,
  openItems,
  openTab,
  readerTab,
  sidePanelsTab
} from './panel-tabs-samples'

/** Changes in its tab: the approved panel below the one header bar, unchanged. */
export const changes = defineFixture({
  render: () => (
    <PanelFrame width={480}>
      <PanelTabsDemo current="changes" />
    </PanelFrame>
  )
})

/** "+" opened the Open page in a new tab. */
export const openPage = defineFixture({
  render: () => (
    <PanelFrame width={480}>
      <PanelTabsDemo tabs={[changesTab, filesTab, openTab]} current="new" />
    </PanelFrame>
  )
})

/** Nothing else open: the panel is the Open page; the workspace is clean. */
export const nothingOpen = defineFixture({
  render: () => (
    <PanelFrame width={480}>
      <PanelTabsDemo tabs={[openTab]} current="new" openItems={cleanOpenItems} />
    </PanelFrame>
  )
})

/** More tabs than fit: names shorten first, then the strip scrolls sideways. */
export const overflow480 = defineFixture({
  render: () => (
    <PanelFrame width={480}>
      <PanelTabsDemo tabs={manyTabs} current={readerTab.id} />
    </PanelFrame>
  )
})

/** The narrowest panel. */
export const overflow320 = defineFixture({
  render: () => (
    <PanelFrame width={320}>
      <PanelTabsDemo tabs={manyTabs} current={sidePanelsTab.id} />
    </PanelFrame>
  )
})

/** The window bar's Session tabs above the panel's, so the two strips are judged together. */
function UnderWindowBar({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <h3 className="text-xs text-muted-foreground">{name}</h3>
      <div className="flex w-120 flex-col bg-sidebar pb-2">
        <div className="flex h-bar items-center px-2">
          <SessionTabsDemo />
        </div>
        <div className="mx-2 flex h-80 flex-col overflow-hidden rounded-xl bg-panel text-foreground">{children}</div>
      </div>
    </div>
  )
}

/** The current tab marked by its text alone, under the Session tabs. */
export const currentTabTreatments = defineFixture({
  render: () => (
    <UnderWindowBar name="Text only">
      <PanelTabsDemo current={sidePanelsTab.id} />
    </UnderWindowBar>
  )
})

export const newTabTools = defineFixture({
  render: () => (
    <PanelFrame width={320}>
      <PanelOpenPage
        items={[...openItems, { id: 'subagents', title: 'Subagents', summary: '1 active · 2 done' }]}
        onOpen={() => undefined}
        paths={['src/index.ts', 'README.md']}
        onOpenFile={() => undefined}
      />
    </PanelFrame>
  )
})
