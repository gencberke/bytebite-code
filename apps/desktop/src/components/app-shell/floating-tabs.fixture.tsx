// Pending proposal, GEN-289: not approved, nothing wired into the app. A brainstorm in pictures:
// how today's Session tabs (the provider's mark, the title, the soft rounded current tab, close on
// the tab, + for a new tab) live on the floating layout's window bar, over the backdrop, beside
// the bar's controls and above the floating cards. Each alternative shows three open Sessions on
// the settled conversation; the recommended ones also show many tabs, the New session draft, the
// folded sidebar and the side panel. With one Session open the centered title stays (GEN-246).
import { gitProject } from '@/components/new-session/new-session-samples'
import { draftTab } from '@/components/session-tabs/session-tabs'
import { defineFixture } from '@/fixtures/define-fixture'
import { FloatingScreenDemo, NewSessionOnBackdrop, settledTurns, type FloatingTabsLayout } from './floating-screen-demo'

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

function Tabs({ layout }: { layout: FloatingTabsLayout }) {
  return <FloatingScreenDemo tabs tabsLayout={layout} timeline={settledTurns} composer={{}} />
}

/** Today's strip as in the live app: after the leading controls, its own + after the last tab. */
export const tabsLeading = defineFixture({ width, render: () => <Tabs layout="leading" /> })

/** The strip as one group in the middle of the window, where the single title sits, with its +. */
export const tabsCentered = defineFixture({ width, render: () => <Tabs layout="centered" /> })

/** The strip over the conversation's column: from the sidebar card's edge to the detail column's. */
export const tabsOverConversation = defineFixture({ width, render: () => <Tabs layout="conversation" /> })

/**
 * A fifth idea: the conversation's column, but the strip as a group in its middle, so it sits
 * over the reading column and the composer as the single title does over the window.
 */
export const tabsOverConversationCentered = defineFixture({
  width,
  render: () => <Tabs layout="conversationCentered" />
})

/** The strip in one floating capsule, a card of the family, in the middle of the window. */
export const tabsCapsule = defineFixture({ width, render: () => <Tabs layout="capsule" /> })

/** States for the recommended alternatives. */
function recommendedStates({ layout }: { layout: FloatingTabsLayout }) {
  return {
    Many: () => (
      <FloatingScreenDemo tabs tabsLayout={layout} openTabs={[...eightTabs]} timeline={settledTurns} composer={{}} />
    ),
    WithDraft: () => (
      <FloatingScreenDemo
        tabs
        tabsLayout={layout}
        newSessionOpen
        openTabs={['idempotency', 'engineIpc', 'backpressure', draftTab]}
        center={<NewSessionOnBackdrop location={gitProject} />}
      />
    ),
    SidebarFolded: () => (
      <FloatingScreenDemo tabs tabsLayout={layout} collapsed timeline={settledTurns} composer={{}} />
    ),
    SidePanelOpen: () => (
      <FloatingScreenDemo tabs tabsLayout={layout} sidePanel="changes" timeline={settledTurns} composer={{}} />
    )
  }
}

const conversation = recommendedStates({ layout: 'conversation' })
export const tabsOverConversationMany = defineFixture({ width, render: conversation.Many })
export const tabsOverConversationWithDraft = defineFixture({ width, render: conversation.WithDraft })
export const tabsOverConversationSidebarFolded = defineFixture({ width, render: conversation.SidebarFolded })
export const tabsOverConversationSidePanelOpen = defineFixture({ width, render: conversation.SidePanelOpen })

const centered = recommendedStates({ layout: 'centered' })
export const tabsCenteredMany = defineFixture({ width, render: centered.Many })
export const tabsCenteredWithDraft = defineFixture({ width, render: centered.WithDraft })
export const tabsCenteredSidebarFolded = defineFixture({ width, render: centered.SidebarFolded })
export const tabsCenteredSidePanelOpen = defineFixture({ width, render: centered.SidePanelOpen })
