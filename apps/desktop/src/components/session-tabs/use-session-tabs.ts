import { useState } from 'react'
import {
  closeSessionTab,
  draftTab,
  followSelection,
  openSessionTabs,
  pruneSessionTabs,
  visibleSessionTabs
} from './session-tabs'

type SessionTabsOptions = {
  /** The app's selected Session; none while the New session draft is showing. */
  selected?: string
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
  exists,
  listed = true,
  onSelect,
  onOpenDraft,
  initialTabs
}: SessionTabsOptions) {
  const current = selected ?? draftTab
  const [stored, setStored] = useState(() => openSessionTabs(current, initialTabs))
  // Follow a selection made anywhere (sidebar, search, shortcuts, the first message of a draft)
  // during render, so the strip never draws a frame with the previous tab current.
  let tabs = stored
  if (stored.current !== current) tabs = followSelection(stored, current)
  if (listed) tabs = pruneSessionTabs(tabs, exists)
  if (tabs !== stored) setStored(tabs)
  const go = (id: string) => (id === draftTab ? onOpenDraft() : onSelect(id))

  return {
    ids: visibleSessionTabs(tabs, exists),
    current: tabs.current,
    select: go,
    close: (id: string) => {
      // Only a tab the strip shows can be selected next.
      const result = closeSessionTab({ ...tabs, ids: visibleSessionTabs(tabs, exists) }, id)
      setStored(result.tabs)
      if (result.select) go(result.select)
    },
    /** A new tab beside the current one with the draft, or the draft's tab when it is open. */
    openDraftTab: () => {
      if (tabs.ids.includes(draftTab)) return go(draftTab)
      setStored({ ...tabs, besideNext: true })
      onOpenDraft()
    }
  }
}
