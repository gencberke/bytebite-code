// Pending proposal, GEN-289: not approved, nothing wired into the app. Today's Session tabs (the
// provider's mark, the title, the soft rounded current tab, close on the tab, + for a new tab) on
// the floating layout's window bar, over the conversation's column: from the sidebar card's edge
// to the detail column's or the side panel's. The owner chose this placement from five drawn
// (GEN-290); with one Session open the centered title stays (GEN-246).
import { gitProject } from '@/components/new-session/new-session-samples'
import { draftTab } from '@/components/session-tabs/session-tabs'
import { defineFixture } from '@/fixtures/define-fixture'
import { FloatingScreenDemo, NewSessionOnBackdrop, settledTurns } from './floating-screen-demo'

const width = 1440

/** Eight open Sessions: more than the bar holds at full width. */
const eightTabs = [
  'idempotency',
  'engineIpc',
  'backpressure',
  'designReference',
  'flakyTest',
  'settlementStates',
  'outline',
  'literature'
] as const

/** Three open Sessions on the settled conversation. */
export const tabsOverConversation = defineFixture({
  width,
  render: () => <FloatingScreenDemo tabs timeline={settledTurns} composer={{}} />
})

/** More tabs than the bar holds: the current tab keeps its title, the others shrink to their mark. */
export const tabsOverConversationMany = defineFixture({
  width,
  render: () => <FloatingScreenDemo tabs openTabs={[...eightTabs]} timeline={settledTurns} composer={{}} />
})

/** The New session draft as the last tab. */
export const tabsOverConversationWithDraft = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo
      tabs
      newSessionOpen
      openTabs={['idempotency', 'engineIpc', 'backpressure', draftTab]}
      center={<NewSessionOnBackdrop location={gitProject} />}
    />
  )
})

/** The sidebar folded to its rail: the strip starts after the rail. */
export const tabsOverConversationSidebarFolded = defineFixture({
  width,
  render: () => <FloatingScreenDemo tabs collapsed timeline={settledTurns} composer={{}} />
})

/** The side panel open: the strip ends at the panel's edge. */
export const tabsOverConversationSidePanelOpen = defineFixture({
  width,
  render: () => <FloatingScreenDemo tabs sidePanel="changes" timeline={settledTurns} composer={{}} />
})
