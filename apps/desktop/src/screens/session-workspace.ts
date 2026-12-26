import { SessionController } from '@/app/session-controller'
import { ViewStore } from '@/app/view-store'
import { draftTab, followSelection, openSessionTabs, pruneSessionTabs } from '@/components/session-tabs/session-tabs'
import {
  panes,
  placeInLayout,
  replacePane,
  withoutPane,
  withoutTab,
  type Layout,
  type Pane,
  type Placement
} from '@/components/session-tabs/session-layout'

const session = (id: string) => (id === draftTab ? undefined : id)
type Workspace = { layout: Layout; focused: string }
type Group = Pane & { controller: SessionController }

/** Window-local navigation. Only a successful selection can publish a move.
 * Preserve the controller of a visible Session when it moves to another group. */
export class SessionWorkspace {
  readonly view: ViewStore<Workspace>
  /** The Settings tab: the pane whose strip holds it, and whether it covers the frame. */
  readonly settings = new ViewStore<{
    pane?: string
    shown: boolean
    extensions?: { harness?: string; folder?: string; query?: string; noMatch?: boolean }
  }>({ shown: false })
  private readonly root: SessionController
  private controllers: Map<string, SessionController>
  private serial = 1
  private operation = 0
  private navigation = 0
  private pending = false
  private beside = new Set<SessionController>()

  constructor(root: SessionController) {
    this.root = root
    this.controllers = new Map([['1', root]])
    this.view = new ViewStore<Workspace>({
      layout: { key: '1', tabs: openSessionTabs(root.read().selected ?? draftTab) },
      focused: '1'
    })
  }

  connect = () => {
    this.bind(this.root)
    const stop = this.root.frame.subscribe(() => this.prune())
    return () => {
      this.operation++
      stop()
      this.root.paneNavigation = undefined
      for (const controller of this.controllers.values()) {
        controller.paneNavigation = undefined
        if (controller !== this.root) controller.close()
      }
    }
  }

  private bind(controller: SessionController) {
    controller.paneNavigation = {
      manageExtensions: (harness, folder, query, noMatch) => {
        if (controller === this.active())
          this.settings.publish({
            pane: this.settings.read().pane,
            shown: false,
            extensions: { harness, folder, query, noMatch }
          })
      },
      redirect: (id) => {
        const owner = this.groups().find((p) => p.tabs.ids.includes(id ?? draftTab))?.controller
        if (owner && owner !== controller) return owner
      },
      focus: () => this.focus(controller),
      active: () => this.active(),
      generation: () => this.navigation,
      received: (id) => {
        const { layout, focused } = this.view.read()
        const group = this.groups().find((p) => p.controller === controller)
        if (!group || group.tabs.current !== draftTab || this.groups().some((p) => p.tabs.ids.includes(id))) return
        const tabs = followSelection(group.tabs, id)
        controller.showPane(id)
        this.view.publish({ layout: replacePane(layout, { key: group.key, tabs }), focused })
      },
      begin: () => {
        this.hideSettings()
        const token = ++this.navigation
        this.operation++
        return () => {
          if (this.navigation === token) return true
          this.beside.delete(controller)
          return false
        }
      },
      selected: () => {
        const pane = this.groups().find((p) => p.controller === controller)
        if (!pane) return
        const { selected, dashboard } = controller.read()
        const besideNext = this.beside.delete(controller) && !selected
        const id = selected ?? draftTab
        const { layout } = this.view.read()
        const tabs =
          dashboard || id === pane.tabs.current ? pane.tabs : followSelection({ ...pane.tabs, besideNext }, id)
        this.view.publish({ layout: replacePane(layout, { key: pane.key, tabs }), focused: pane.key })
        this.prune()
      },
      leaving: (id) => {
        const { layout, focused } = this.view.read()
        const pane = panes(layout).find((p) => p.tabs.current === id)
        if (!pane) return
        // Deleting or archiving the current Session returns to the launch draft.
        // When another group owns it already, leave that group and its work alone.
        const otherDraft = panes(layout).some((p) => p !== pane && p.tabs.ids.includes(draftTab))
        const next = otherDraft
          ? withoutTab(layout, pane, id)
          : replacePane(layout, {
              ...pane,
              tabs: pruneSessionTabs(followSelection(pane.tabs, draftTab), (tab) => tab !== id)
            })
        this.apply(next, panes(next).find((p) => p.key === focused)?.key ?? panes(next)[0]!.key)
        if (pane.key === focused && this.active().read().selected)
          void this.active().requestPaneFocus(this.active().read().selected)
      }
    }
  }

  private prune() {
    const frame = this.root.frame.read()
    if (!frame.connected) return
    const { layout, focused } = this.view.read()
    let next = layout
    for (const pane of panes(layout)) {
      const tabs = pruneSessionTabs(pane.tabs, (id) => frame.sessionIds.includes(id))
      if (tabs !== pane.tabs) next = replacePane(next, { ...pane, tabs })
    }
    if (layout !== next) this.view.publish({ layout: next, focused })
  }

  groups(): Group[] {
    return panes(this.view.read().layout).map((pane) => ({ ...pane, controller: this.controllers.get(pane.key)! }))
  }

  active() {
    return this.controllers.get(this.view.read().focused)!
  }

  private apply(layout: Layout, focused: string) {
    const next = new Map<string, SessionController>()
    const available = new Set(this.controllers.values())
    const created = new Set<SessionController>()
    const preservedDashboards = new Set<SessionController>()
    const groups = panes(layout)
    // Preserve panes currently showing Dashboard when their pane key and underlying tab stay unchanged.
    for (const pane of groups) {
      const preferred = this.controllers.get(pane.key)
      const previousPane = panes(this.view.read().layout).find((p) => p.key === pane.key)
      if (
        preferred &&
        available.has(preferred) &&
        preferred.read().dashboard &&
        preferred.read().selected === undefined &&
        previousPane?.tabs.current === pane.tabs.current
      ) {
        next.set(pane.key, preferred)
        available.delete(preferred)
        preservedDashboards.add(preferred)
      }
    }
    // Retain visible histories first, even when the group they came from disappeared.
    for (const pane of groups) {
      if (next.has(pane.key)) continue
      const existing = [...available].find(
        (c) => c.read().selected === session(pane.tabs.current) && !c.read().dashboard
      )
      if (existing) {
        next.set(pane.key, existing)
        available.delete(existing)
      }
    }
    for (const pane of groups) {
      if (next.has(pane.key)) continue
      const preferred = this.controllers.get(pane.key)
      let controller = preferred && available.has(preferred) ? preferred : [...available][0]
      if (!controller && ![...next.values()].includes(this.root)) controller = this.root
      if (!controller) {
        controller = new SessionController(this.root.source.createPane!(), this.root.platform, this.root)
        this.bind(controller)
        created.add(controller)
      }
      available.delete(controller)
      next.set(pane.key, controller)
    }
    this.controllers = next
    for (const pane of groups) {
      const controller = next.get(pane.key)!
      if (preservedDashboards.has(controller)) continue
      const target = session(pane.tabs.current)
      const view = controller.read()
      if (created.has(controller) || view.selectionPending || view.selected !== target || view.dashboard)
        controller.showPane(target)
    }
    for (const controller of available) {
      if (controller === this.root) controller.showPane()
      else {
        controller.paneNavigation = undefined
        controller.close()
      }
    }
    this.view.publish({ layout, focused })
  }

  private async commit(layout: Layout, focused: string) {
    const start = this.view.read()
    const focusedPane = panes(layout).find((p) => p.key === focused)!
    const previousFocusedPane = panes(start.layout).find((p) => p.key === focused)
    const focusedController = this.controllers.get(focused)
    const staysDashboard =
      focusedController?.read().dashboard === true &&
      focusedController.read().selected === undefined &&
      previousFocusedPane?.tabs.current === focusedPane.tabs.current
    const targetSession = staysDashboard ? undefined : session(focusedPane.tabs.current)
    if (this.pending || this.groups().some((p) => p.controller.read().selectionPending)) return
    const operation = ++this.operation
    this.pending = true
    try {
      const accepted =
        this.active().read().selected === targetSession || (await this.active().requestPaneFocus(targetSession))
      if (
        !accepted ||
        this.operation !== operation ||
        this.view.read() !== start ||
        this.groups().some((p) => p.controller.read().selectionPending)
      )
        return
      this.navigation++
      this.apply(layout, focused)
    } finally {
      this.pending = false
    }
  }

  /** Opens Settings beside the focused pane's tabs, or shows its open tab. */
  openSettings = () => this.settings.publish({ pane: this.settingsPane() ?? this.view.read().focused, shown: true })

  /** Extensions covers the window without adding a tab or selecting an empty draft. */
  openExtensions = () => this.settings.publish({ pane: this.settings.read().pane, shown: false, extensions: {} })

  /** Returns to the Sessions and keeps the tab. Every navigation does. */
  hideSettings = () => this.settings.publish({ pane: this.settings.read().pane, shown: false })

  closeSettings = () => this.settings.publish({ shown: false })

  /** The pane whose strip holds the Settings tab; the focused one takes it over from a closed pane. */
  settingsPane() {
    const { pane } = this.settings.read()
    if (!pane) return undefined
    const { layout, focused } = this.view.read()
    return panes(layout).some(({ key }) => key === pane) ? pane : focused
  }

  focus = async (controller: SessionController) => {
    this.hideSettings()
    const { layout, focused } = this.view.read()
    const group = this.groups().find((p) => p.controller === controller)
    if (!group) return false
    if (group.key === focused) return true
    this.navigation++
    this.operation++
    this.view.publish({ layout, focused: group.key })
    return controller.requestPaneFocus(controller.read().selected)
  }

  place = (id: string, drop: Placement, fromSidebar: boolean) => {
    const { layout, focused } = this.view.read()
    if (drop.direction && !this.root.source.createPane) return
    if (fromSidebar && !this.root.frame.read().sessionIds.includes(id)) return
    const next = placeInLayout(layout, id, drop, String(++this.serial), fromSidebar)
    if (next === layout) return
    const reorder =
      !fromSidebar && !drop.direction && panes(layout).some((p) => p.key === drop.pane && p.tabs.ids.includes(id))
    void this.commit(next, reorder ? focused : panes(next).find((p) => p.tabs.ids.includes(id))!.key)
  }

  closePane = (key: string) => {
    const { layout } = this.view.read()
    const next = withoutPane(layout, key)
    if (next !== layout) void this.commit(next, panes(next)[0]!.key)
  }

  tabs(group: Group) {
    const { key, controller, tabs } = group
    return {
      ...tabs,
      select: (id: string) => {
        if (id === tabs.current && !controller.read().dashboard) void this.focus(controller)
        else if (id === draftTab) void controller.openDraft()
        else void controller.select(id)
      },
      close: (id: string) => {
        const { layout, focused } = this.view.read()
        const pane = panes(layout).find((p) => p.key === key)
        if (!pane || !pane.tabs.ids.includes(id)) return
        const next = withoutTab(layout, pane, id)
        void this.commit(next, panes(next).find((p) => p.key === focused)?.key ?? panes(next)[0]!.key)
      },
      openDraftTab: () => {
        if (!this.groups().some((p) => p.tabs.ids.includes(draftTab))) this.beside.add(controller)
        void controller.openDraft()
      }
    }
  }
}
