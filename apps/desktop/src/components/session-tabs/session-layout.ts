import {
  closeSessionTab,
  draftTab,
  followSelection,
  openSessionTabs,
  placeSessionTab,
  type SessionTabs
} from './session-tabs'

export type Direction = 'left' | 'right' | 'top' | 'bottom'
export type Pane = { key: string; tabs: SessionTabs }
export type Layout = Pane | { axis: 'horizontal' | 'vertical'; first: Layout; second: Layout }
export type Placement = { pane: string; direction?: Direction; before?: string }
export type Rect = { left: number; top: number; width: number; height: number }

export function panes(layout: Layout): Pane[] {
  return 'tabs' in layout ? [layout] : [...panes(layout.first), ...panes(layout.second)]
}

export function paneRects(
  layout: Layout,
  rect: Rect = { left: 0, top: 0, width: 100, height: 100 }
): (Pane & { rect: Rect })[] {
  if ('tabs' in layout) return [{ ...layout, rect }]
  const horizontal = layout.axis === 'horizontal'
  const half = horizontal ? { ...rect, width: rect.width / 2 } : { ...rect, height: rect.height / 2 }
  const next = horizontal ? { ...half, left: half.left + half.width } : { ...half, top: half.top + half.height }
  return [...paneRects(layout.first, half), ...paneRects(layout.second, next)]
}

export function replacePane(layout: Layout, key: string, replacement?: Layout): Layout | undefined {
  if ('tabs' in layout) return layout.key === key ? replacement : layout
  const first = replacePane(layout.first, key, replacement)
  const second = replacePane(layout.second, key, replacement)
  if (!first || !second) return first ?? second
  return first === layout.first && second === layout.second ? layout : { ...layout, first, second }
}

/** Closing an empty group promotes its sibling. Only the last group falls back to New session. */
export function withoutTab(layout: Layout, pane: Pane, id: string): Layout {
  if (pane.tabs.ids.length === 1 && pane.tabs.ids[0] === id && layout !== pane) return replacePane(layout, pane.key)!
  const { tabs, select } = closeSessionTab(pane.tabs, id)
  return replacePane(layout, pane.key, { ...pane, tabs: select ? followSelection(tabs, select) : tabs })!
}

/** Compute the complete edit before touching selection or any visible tab. */
export function placeInLayout(
  layout: Layout,
  id: string,
  drop: Placement,
  newKey: string,
  fromSidebar: boolean
): Layout {
  const groups = panes(layout)
  const source = groups.find((pane) => pane.tabs.ids.includes(id))
  const target = groups.find((pane) => pane.key === drop.pane)
  if (!target || (!source && !fromSidebar) || (id === draftTab && fromSidebar)) return layout
  if (!drop.direction) {
    if (drop.before && !target.tabs.ids.includes(drop.before)) return layout
    const base = source && source !== target ? withoutTab(layout, source, id) : layout
    const tabs = placeSessionTab(target.tabs, id, drop.before)
    return replacePane(base, target.key, {
      ...target,
      tabs: source === target && !fromSidebar ? tabs : followSelection(tabs, id)
    })!
  }
  if (source === target && target.tabs.ids.length === 1) return layout
  const base = source ? withoutTab(layout, source, id) : layout
  const kept = panes(base).find((pane) => pane.key === target.key)!
  const added = { key: newKey, tabs: openSessionTabs(id) }
  const before = drop.direction === 'left' || drop.direction === 'top'
  return replacePane(base, target.key, {
    axis: drop.direction === 'left' || drop.direction === 'right' ? 'horizontal' : 'vertical',
    first: before ? added : kept,
    second: before ? kept : added
  })!
}
