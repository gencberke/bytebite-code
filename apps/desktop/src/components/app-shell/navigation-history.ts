import { useState } from 'react'

/** A place the user opened: a Session, or the New session draft (`null`). */
export type Place = string | null

export type NavigationHistory = { places: Place[]; index: number }

/** The most places kept; the oldest go first. */
const limit = 100

export function startHistory(current: Place): NavigationHistory {
  return { places: [current], index: 0 }
}

/** Opening a place (anywhere but Back and Forward) drops the places ahead and adds it. */
export function visit(history: NavigationHistory, place: Place): NavigationHistory {
  if (history.places[history.index] === place) return history
  const places = [...history.places.slice(0, history.index + 1), place].slice(-limit)
  return { places, index: places.length - 1 }
}

/**
 * The nearest place before (`-1`) or after (`1`) the current one that still exists, and the
 * history moved onto it; none when there is nowhere to go. A deleted Session is skipped.
 */
export function step(
  history: NavigationHistory,
  direction: -1 | 1,
  exists: (id: string) => boolean
): { history: NavigationHistory; place: Place } | undefined {
  for (let index = history.index + direction; index >= 0 && index < history.places.length; index += direction) {
    const place = history.places[index]
    if (place === undefined) return undefined
    if (place === null || exists(place)) return { history: { ...history, index }, place }
  }
  return undefined
}

type Options = {
  /** The selected Session; none while the New session draft shows. */
  selected?: string
  selectionPending: boolean
  exists: (id: string) => boolean
  onSelect: (id: string) => void
  onOpenDraft: () => void
}

/**
 * Back and forward through the places opened in this window, as a browser does (D-59). It
 * follows every selection, from the sidebar, tabs, search or shortcuts; moving back or forward
 * selects without adding a place.
 */
export function useNavigationHistory({ selected, selectionPending, exists, onSelect, onOpenDraft }: Options) {
  const current = selected ?? null
  const [stored, setStored] = useState(() => startHistory(current))
  const [destination, setDestination] = useState<ReturnType<typeof step>>()
  const awaitingSelection = destination !== undefined && selectionPending
  // Selection can be refused or superseded. Keep the cursor where the user was until
  // the resulting place is known, ignoring intermediate receipts while switching.
  let history = stored
  if (!awaitingSelection) {
    history = destination?.place === current ? destination.history : visit(stored, current)
    if (history !== stored) setStored(history)
    if (destination) setDestination(undefined)
  }
  const go = (direction: -1 | 1) => {
    const next = step(history, direction, exists)
    if (!next || (awaitingSelection && next.history.index === destination.history.index)) return
    if (next.place === null) onOpenDraft()
    else onSelect(next.place)
    setDestination(next)
  }
  return {
    canGoBack: step(history, -1, exists) !== undefined,
    canGoForward: step(history, 1, exists) !== undefined,
    back: () => go(-1),
    forward: () => go(1)
  }
}
