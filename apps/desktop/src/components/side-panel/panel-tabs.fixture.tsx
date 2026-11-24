// Pending GEN-250 composites (D-62): the side panel as tabs. The approved tool-list fixtures
// (panel-tools) stay as they are until the owner accepts these.
import { defineFixture } from '@/fixtures/define-fixture'
import { PanelFrame } from '@/fixtures/panel-frame'
import { PanelTabsDemo } from './panel-tabs-demo'
import { quietPanelTabs } from './panel-tabs-samples'

/** Changes shown in its tab, its approved content unchanged below the strip. */
export const changesTab = defineFixture({
  render: () => (
    <PanelFrame width={480}>
      <PanelTabsDemo tab="changes" />
    </PanelFrame>
  )
})

export const filesTab = defineFixture({
  render: () => (
    <PanelFrame width={480}>
      <PanelTabsDemo tab="files" />
    </PanelFrame>
  )
})

export const backgroundTasksTab = defineFixture({
  render: () => (
    <PanelFrame width={480}>
      <PanelTabsDemo tab="tasks" />
    </PanelFrame>
  )
})

/** A clean workspace and nothing running: no counts. */
export const quietTabs = defineFixture({
  render: () => (
    <PanelFrame width={480}>
      <PanelTabsDemo tab="changes" tabs={quietPanelTabs} changes={{ kind: 'ready', files: [] }} />
    </PanelFrame>
  )
})

/** The narrowest panel (320 px): each tab drops to its icon and count; its name is its tooltip. */
export const narrowest = defineFixture({
  render: () => (
    <PanelFrame width={320}>
      <PanelTabsDemo tab="changes" compact />
    </PanelFrame>
  )
})

export const narrowestTasks = defineFixture({
  render: () => (
    <PanelFrame width={320}>
      <PanelTabsDemo tab="tasks" compact />
    </PanelFrame>
  )
})
