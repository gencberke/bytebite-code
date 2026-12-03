// Pending proposal, GEN-289: not approved, nothing wired into the app. The floating layout after
// the owner's reference: the ocean scene fills the window and the sidebar (its rail set in), the
// Session detail cards, the side panel and the composer float on it. The approved AppShell and
// its fixtures are unchanged. Add states through `FloatingScreenDemo` (floating-screen-demo.tsx).
import { gitProject } from '@/components/new-session/new-session-samples'
import { defineFixture } from '@/fixtures/define-fixture'
import { DetailPlaceholder, FloatingScreenDemo, NewSessionOnBackdrop, settledTurns } from './floating-screen-demo'

/** The width of the frame: the reference's proportions at 1440 by 900. */
const width = 1440

/** One Session open: its title on the window bar, the Projects view, the detail card. */
export const settledSession = defineFixture({
  width,
  render: () => <FloatingScreenDemo timeline={settledTurns} composer={{}} shortcuts />
})

/** The New session draft on the full backdrop; the list header's New session is the current place. */
export const newSession = defineFixture({
  width,
  render: () => <FloatingScreenDemo newSessionOpen center={<NewSessionOnBackdrop location={gitProject} />} />
})

/** The sidebar collapsed to its rail, a slim floating card. */
export const sidebarRailOnly = defineFixture({
  width,
  render: () => <FloatingScreenDemo timeline={settledTurns} composer={{}} collapsed />
})

/** Activity view, by attention, with several Sessions open in the tab strip. */
export const activityView = defineFixture({
  width,
  render: () => <FloatingScreenDemo view="activity" tabs timeline={settledTurns} composer={{}} />
})

/** Changes open in the side panel card, in place of the detail column. */
export const changesOpen = defineFixture({
  width,
  render: () => <FloatingScreenDemo sidePanel="changes" timeline={settledTurns} composer={{}} />
})

/**
 * Changes open, and the Session details opened over it from the window bar: while the side panel
 * has the detail column's place, the details open in today's popover (owner, 2026-12-03).
 */
export const changesOpenWithDetails = defineFixture({
  width,
  render: () => <FloatingScreenDemo sidePanel="changes" detailsPopoverOpen timeline={settledTurns} composer={{}} />
})

/**
 * Several Sessions open: today's tab strip over the conversation's column, from the sidebar card's
 * edge to the detail column's, its + after the last tab (the placement chosen in floating-tabs).
 */
export const severalSessionsOpen = defineFixture({
  width,
  render: () => <FloatingScreenDemo tabs timeline={settledTurns} composer={{}} />
})

/**
 * The quieter brand tile, for the owner to choose against the bright one (every other state):
 * the tile one recess step down, the hammerhead in the text color.
 */
export const brandTileQuiet = defineFixture({
  width,
  render: () => <FloatingScreenDemo brandTone="quiet" timeline={settledTurns} composer={{}} />
})

/** More detail cards than the window holds: the column scrolls, the cards' shadows uncut. */
export const detailColumnScrolls = defineFixture({
  width,
  render: () => (
    <FloatingScreenDemo
      timeline={settledTurns}
      composer={{}}
      detail={
        <>
          {Array.from({ length: 10 }, (_, index) => (
            <DetailPlaceholder key={index} />
          ))}
        </>
      }
    />
  )
})
