import { useState } from 'react'
import {
  closeSessionTab,
  draftTab,
  followSelection,
  openSessionTabs,
  placeSessionTab,
  pruneSessionTabs,
  visibleSessionTabs
} from './session-tabs'

type SessionTabsOptions = {
  /** The app's selected Session; none while the New session draft is showing. */
  selected?: string
  /** Whether the app is still resolving its latest selection request. */
  selectionPending?: boolean
  /** Whether a Session is listed, so a deleted or archived Session's tab goes away. */
  exists: (id: string) => boolean
  /** Whether `exists` reads a loaded list; before that, tabs are hidden but kept. Defaults to true. */
  listed?: boolean
  onSelect: (id: string) => void
  onOpenDraft: () => void
  /** The tabs to open with besides the current one (fixtures). */
  initialTabs?: string[]
}

/**
 * The window bar's tabs for one window. They are view state: they follow the selection, and a
 * restart opens with the selected Session in one tab.
 */
export function useSessionTabs({
  selected,
  selectionPending = false,
  exists,
  listed = true,
  onSelect,
  onOpenDraft,
  initialTabs
}: SessionTabsOptions) {
  const current = selected ?? draftTab
  const [stored, setStored] = useState(() => openSessionTabs(current, initialTabs))
  const [change, setChange] = useState<
    { kind: 'close'; id: string; next: string } | { kind: 'openDraft' } | { kind: 'place'; id: string; before?: string }
  >()
  // Keep the existing tabs while selection is pending. Closing the current tab
  // or opening one beside it takes effect only at its requested destination.
  let tabs = stored
  if (!selectionPending) {
    if (change?.kind === 'close' && change.next === current) tabs = closeSessionTab(tabs, change.id).tabs
    if (change?.kind === 'openDraft' && current === draftTab) tabs = { ...tabs, besideNext: true }
    if (change?.kind === 'place' && current === change.id) tabs = placeSessionTab(tabs, current, change.before)
    if (tabs.current !== current) tabs = followSelection(tabs, current)
    if (change) setChange(undefined)
  }
  if (listed) tabs = pruneSessionTabs(tabs, exists)
  if (tabs !== stored) setStored(tabs)
  const go = (id: string) => (id === draftTab ? onOpenDraft() : onSelect(id))

  return {
    ids: visibleSessionTabs(tabs, exists),
    current: tabs.current,
    select: go,
    place: (id: string, before: string | undefined, fromSidebar: boolean) => {
      if (selectionPending || !listed) return
      if (!fromSidebar || current === id) {
        if (tabs.ids.includes(id)) setStored(placeSessionTab(tabs, id, before))
      } else if (exists(id)) {
        setChange({ kind: 'place', id, before })
        go(id)
      }
    },
    close: (id: string) => {
      // Only a tab the strip shows can be selected next.
      const result = closeSessionTab({ ...tabs, ids: visibleSessionTabs(tabs, exists) }, id)
      if (result.select) {
        setChange({ kind: 'close', id, next: result.select })
        go(result.select)
      } else setStored(result.tabs)
    },
    /** A new tab beside the current one with the draft, or the draft's tab when it is open. */
    openDraftTab: () => {
      if (tabs.ids.includes(draftTab)) return go(draftTab)
      setChange({ kind: 'openDraft' })
      onOpenDraft()
    }
  }
}
