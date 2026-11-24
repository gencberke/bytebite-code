// Pending GEN-250 composites (D-62): the side panel as tabs of what is open in it, after T3 Code's
// panel tabs and the Codex app's panel (owner reference, 2026-11-24). The approved tool-list
// fixtures (panel-tools) stay as they are until the owner accepts these. Background tasks are not
// a tab: they live in the Session popover and the conversation.
import type { ReactNode } from 'react'
import { SessionTabsDemo } from '@/components/session-tabs/session-tabs-demo'
import { defineFixture } from '@/fixtures/define-fixture'
import { PanelFrame } from '@/fixtures/panel-frame'
import { PanelTabsDemo } from './panel-tabs-demo'
import { changesTab, cleanOpenItems, filesTab, manyTabs, openTab, readerTab, sidePanelsTab } from './panel-tabs-samples'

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
      <PanelTabsDemo tabs={[changesTab, filesTab, openTab]} current="open" />
    </PanelFrame>
  )
})

/** Nothing else open: the panel is the Open page; the workspace is clean. */
export const nothingOpen = defineFixture({
  render: () => (
    <PanelFrame width={480}>
      <PanelTabsDemo tabs={[openTab]} current="open" openItems={cleanOpenItems} />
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

/** The current tab as text only (chosen) beside the soft fill, both under the Session tabs. */
export const currentTabTreatments = defineFixture({
  render: () => (
    <div className="flex gap-6">
      <UnderWindowBar name="Text only (chosen)">
        <PanelTabsDemo current={sidePanelsTab.id} />
      </UnderWindowBar>
      <UnderWindowBar name="Soft fill">
        <PanelTabsDemo current={sidePanelsTab.id} style="fill" />
      </UnderWindowBar>
    </div>
  )
})
