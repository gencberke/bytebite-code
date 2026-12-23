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
/** The window shows one pane, or two side by side or stacked. */
export type Layout = Pane | { axis: 'horizontal' | 'vertical'; first: Pane; second: Pane }
export type Placement = { pane: string; direction?: Direction; before?: string }
export type Rect = { left: number; top: number; width: number; height: number }

export function panes(layout: Layout): Pane[] {
  return 'tabs' in layout ? [layout] : [layout.first, layout.second]
}

/** Each pane's share of the workspace, in percent. */
export function paneRects(layout: Layout): (Pane & { rect: Rect })[] {
  const whole = { left: 0, top: 0, width: 100, height: 100 }
  if ('tabs' in layout) return [{ ...layout, rect: whole }]
  const half = layout.axis === 'horizontal' ? { ...whole, width: 50 } : { ...whole, height: 50 }
  return [
    { ...layout.first, rect: half },
    { ...layout.second, rect: layout.axis === 'horizontal' ? { ...half, left: 50 } : { ...half, top: 50 } }
  ]
}

export function replacePane(layout: Layout, pane: Pane): Layout {
  if ('tabs' in layout) return layout.key === pane.key ? pane : layout
  if (layout.first.key === pane.key) return { ...layout, first: pane }
  return layout.second.key === pane.key ? { ...layout, second: pane } : layout
}

/** The neighbor takes the whole workspace. The only pane stays. */
export function withoutPane(layout: Layout, key: string): Layout {
  return panes(layout).find((pane) => pane.key !== key) ?? layout
}

/** Closing an empty pane leaves its neighbor. Only the last pane falls back to New session. */
export function withoutTab(layout: Layout, pane: Pane, id: string): Layout {
  if (pane.tabs.ids.length === 1 && pane.tabs.ids[0] === id && layout !== pane) return withoutPane(layout, pane.key)
  const { tabs, select } = closeSessionTab(pane.tabs, id)
  return replacePane(layout, { ...pane, tabs: select ? followSelection(tabs, select) : tabs })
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
    return replacePane(base, { ...target, tabs: source === target && !fromSidebar ? tabs : followSelection(tabs, id) })
  }
  if (source === target && target.tabs.ids.length === 1) return layout
  const base = source ? withoutTab(layout, source, id) : layout
  // Two panes remain, so there is no room for another: the Session opens in the pane under the pointer.
  if (!('tabs' in base)) {
    if (source !== target) return placeInLayout(layout, id, { pane: target.key }, newKey, fromSidebar)
    return target.tabs.current === id || !fromSidebar
      ? layout
      : replacePane(layout, { ...target, tabs: followSelection(target.tabs, id) })
  }
  const added = { key: newKey, tabs: openSessionTabs(id) }
  const before = drop.direction === 'left' || drop.direction === 'top'
  return {
    axis: drop.direction === 'left' || drop.direction === 'right' ? 'horizontal' : 'vertical',
    first: before ? added : base,
    second: before ? base : added
  }
}
