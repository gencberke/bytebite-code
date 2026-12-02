// Design (pending proposal, GEN-289; not approved, nothing wired into the app): the floating
// layout's right side. The Session's details as a column of small cards (`SessionDetail`), and the
// side panel (Changes, Files, a file, the Open page) as one floating card whose content sits in an
// opaque well (main.css, "detail cards and side panel (slice C)").
import type { ReactNode } from 'react'
import {
  countingDetail,
  crowdedDetail,
  detail,
  detailWithTasks,
  quietDetail,
  worktreeDetail
} from '@/components/session-inspector/session-detail-samples'
import type { SessionDetailView } from '@/components/session-inspector/session-detail-view'
import { filesTab, openTab, sidePanelsTab } from '@/components/side-panel/panel-tabs-samples'
import { defineFixture } from '@/fixtures/define-fixture'
import { FloatingScreenDemo, settledTurns } from './floating-screen-demo'
import {
  changesTabHere,
  FloatingSidePanelDemo as SidePanel,
  SessionDetailDemo as Detail
} from './floating-side-panel-demo'

const withDetail = (view: SessionDetailView) =>
  defineFixture({
    width: 1440,
    render: () => <FloatingScreenDemo timeline={settledTurns} detail={<Detail view={view} />} />
  })

const withPanel = (panel: ReactNode) =>
  defineFixture({
    width: 1440,
    render: () => (
      <FloatingScreenDemo
        timeline={settledTurns}
        detail={<Detail view={detail} />}
        sidePanel="changes"
        sidePanelContent={panel}
      />
    )
  })

/** Every card: workspace with changes, two background tasks, the agent, two child Sessions. */
export const detailEverything = withDetail(detail)
/** No Git, no background tasks, nothing delegated, context not reported yet: the cards say so or leave. */
export const detailQuiet = withDetail(quietDetail)
/** Git, the changes still being counted, every background task ended. */
export const detailCounting = withDetail(countingDetail)
/** The Session works in its own worktree. */
export const detailWorktree = withDetail(worktreeDetail)
/** More cards than the window holds: the column scrolls, its cards' shadows uncut at the sides. */
export const detailOverflow = withDetail(crowdedDetail)
/** Variant: the Turn's task list as a card here instead of the tray above the composer. */
export const detailWithTaskList = withDetail(detailWithTasks)

/** Changes open in the side panel card, in place of the detail column. */
export const changesOpen = withPanel(<SidePanel tabs={[changesTabHere, filesTab]} current="changes" />)
/** One file's diff open: its header stays on top while the diff scrolls under it. */
export const changesDiffOpen = withPanel(
  <SidePanel tabs={[changesTabHere, filesTab]} current="changes" expanded={['src/pty/reader.rs']} />
)
export const filesTree = withPanel(<SidePanel tabs={[changesTabHere, filesTab]} current="files" />)
/** A file in its own tab, opened at lines 18–20, syntax colored. */
export const fileOpen = withPanel(
  <SidePanel tabs={[changesTabHere, filesTab, sidePanelsTab]} current={sidePanelsTab.id} />
)
/** "+" opened the Open page: what the panel can show. */
export const panelTools = withPanel(<SidePanel tabs={[changesTabHere, filesTab, openTab]} current="new" />)
