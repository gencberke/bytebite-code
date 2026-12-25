/**
 * The open Session tabs of the window bar (surfaces.md, Shell and sidebar). The strip follows the
 * app's selection the way Capy's window tabs do: a Session already open in a tab becomes current
 * there; otherwise it takes the current tab's place, or opens beside it when the user asked for a
 * new tab. The New session draft is one tab at most, because there is one draft.
 */

/** The New session draft's tab. A Session id never takes this value. */
export const draftTab = '#new-session'

/** The Settings tab. It follows no Session, so it never enters `SessionTabs`. */
export const settingsTab = '#settings'

export type SessionTabs = {
  /** Open tabs in strip order: Session ids and at most one `draftTab`. */
  ids: string[]
  /** The tab the strip last followed. After its tab closes it stays here until the selection moves. */
  current: string
  /** The next selection opens in a new tab beside the current one instead of replacing it. */
  besideNext: boolean
}

/** The tabs a window opens with: the current one, or a given set that holds it. */
export const openSessionTabs = (current: string, ids: string[] = [current]): SessionTabs => ({
  ids: ids.includes(current) ? ids : [...ids, current],
  current,
  besideNext: false
})

/** The app selected `next` (a Session id or `draftTab`). */
export function followSelection(tabs: SessionTabs, next: string): SessionTabs {
  if (tabs.ids.includes(next)) return { ids: tabs.ids, current: next, besideNext: false }
  const at = tabs.ids.indexOf(tabs.current)
  const ids = [...tabs.ids]
  if (at < 0) ids.push(next)
  else if (tabs.besideNext) ids.splice(at + 1, 0, next)
  else ids[at] = next
  return { ids, current: next, besideNext: false }
}

/**
 * Closes a tab. Closing the current tab names the tab to select next: the one that slides into
 * its place, else the one before it. The strip is never empty: closing the last tab leaves the
 * draft's tab.
 */
export function closeSessionTab(tabs: SessionTabs, id: string): { tabs: SessionTabs; select?: string } {
  const at = tabs.ids.indexOf(id)
  if (at < 0) return { tabs }
  const ids = tabs.ids.filter((tab) => tab !== id)
  if (id !== tabs.current) return { tabs: { ...tabs, ids } }
  if (!ids.length) return { tabs: { ids: [draftTab], current: id, besideNext: false }, select: draftTab }
  return { tabs: { ...tabs, ids, besideNext: false }, select: ids[Math.min(at, ids.length - 1)] }
}

/** The tabs to draw: a deleted Session's tab goes away, the current and the draft's tab stay. */
export const visibleSessionTabs = (tabs: SessionTabs, exists: (id: string) => boolean) =>
  tabs.ids.filter((id) => id === draftTab || id === tabs.current || exists(id))

/**
 * Drops the tabs of Sessions that left the list (deleted or archived) unless current, so closing a
 * tab never selects one and a restored Session does not come back in a tab the user did not reopen.
 */
export function pruneSessionTabs(tabs: SessionTabs, exists: (id: string) => boolean): SessionTabs {
  const ids = visibleSessionTabs(tabs, exists)
  return ids.length === tabs.ids.length ? tabs : { ...tabs, ids }
}

/** Insert a sidebar Session or move an open tab without replacing the active tab. */
export function placeSessionTab(tabs: SessionTabs, id: string, before?: string): SessionTabs {
  const ids = tabs.ids.filter((tab) => tab !== id)
  const index = before === undefined ? -1 : ids.indexOf(before)
  ids.splice(index < 0 ? ids.length : index, 0, id)
  return { ...tabs, ids }
}
