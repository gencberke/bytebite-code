/**
 * How an Activity card is laid out (Settings → Sidebar).
 * - `reply`: the Project, computer, age and state; the title; the latest reply.
 * - `details`: the same without the reply.
 * - `title`: the title and state; the Project, computer and age below.
 * - `compact`: one line.
 */
export const sessionCardLayouts = ['reply', 'details', 'title', 'compact'] as const
export type SessionCardLayout = (typeof sessionCardLayouts)[number]

/** Which cards name their computer once the list holds several: other computers' only, or every card. */
export const computerNameChoices = ['others', 'every'] as const
export type ComputerNames = (typeof computerNameChoices)[number]

/**
 * Where the harness mark sits: before the title, with the other lines starting under the title, or at
 * the card's bottom right, with every line starting at the card's edge (owner, 2026-12-28).
 */
export const harnessPlaces = ['start', 'end'] as const
export type HarnessPlace = (typeof harnessPlaces)[number]

export type SessionCardPreferences = {
  layout: SessionCardLayout
  harness: HarnessPlace
  computerNames: ComputerNames
}

export const defaultSessionCards: SessionCardPreferences = {
  layout: 'reply',
  harness: 'start',
  computerNames: 'others'
}
