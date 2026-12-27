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

type Computer = { id: string; prefix: string; root: SessionController }
type Destination = Computer & { sessionId?: string }
type Project = Parameters<SessionController['openDraft']>[0]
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
  readonly root: SessionController
  private controllers: Map<string, SessionController>
  private serial = 1
  private operation = 0
  private navigation = 0
  readonly switching = new ViewStore({ pending: false })
  private readonly computers = new Map<string, Computer>()
  private readonly owners = new WeakMap<SessionController, Computer>()
  private beside = new Set<SessionController>()

  constructor(root: SessionController) {
    this.root = root
    const local = { id: 'local', prefix: '', root }
    this.computers.set(local.id, local)
    this.owners.set(root, local)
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
        if (controller !== this.owner(controller).root) controller.close()
      }
    }
  }

  /** A registration is one authenticated pairing. Its keys die with it, even if the
   * same computer pairs again. Only raw Session ids cross a source boundary. */
  register(id: string, root: SessionController) {
    if (this.computers.has(id)) throw new Error('Computer already registered')
    const computer = { id, prefix: '#remote-' + ++this.serial + '/', root }
    this.computers.set(id, computer)
    this.owners.set(root, computer)
    this.bind(root)
    const stop = root.frame.subscribe(() => this.prune())
    return () => {
      stop()
      if (this.computers.get(id) !== computer) return
      this.computers.delete(id)
      root.paneNavigation = undefined
      this.operation++
      this.navigation++
      this.switching.publish({ pending: false })
      const { layout: start, focused } = this.view.read()
      let layout = start
      for (const pane of panes(start)) {
        for (const tab of pane.tabs.ids) {
          if (!tab.startsWith(computer.prefix)) continue
          const group = panes(layout).find((p) => p.key === pane.key)
          if (group) layout = withoutTab(layout, group, tab)
        }
      }
      if (layout !== start)
        this.apply(layout, panes(layout).find((p) => p.key === focused)?.key ?? panes(layout)[0]!.key)
    }
  }

  private owner(controller: SessionController) {
    return this.owners.get(controller)!
  }

  computer(controller: SessionController) {
    return this.owner(controller).id
  }

  key(controller: SessionController, sessionId?: string) {
    return this.owner(controller).prefix + (sessionId ?? draftTab)
  }

  target(key: string): Destination | undefined {
    const owner = key.startsWith('#remote-')
      ? [...this.computers.values()].find((entry) => entry.prefix && key.startsWith(entry.prefix))
      : this.computers.get('local')
    if (!owner) return
    const id = key.slice(owner.prefix.length)
    return { ...owner, sessionId: id === draftTab ? undefined : id }
  }

  exists = (key: string) => {
    const target = this.target(key)
    return !!target && (!target.sessionId || target.root.frame.read().sessionIds.includes(target.sessionId))
  }

  openAt = async (id: string, sessionId?: string, options?: { project?: Project; archived?: boolean }) => {
    const computer = this.computers.get(id)
    if (!computer) return false
    return this.open(this.key(computer.root, sessionId), options)
  }

  open = async (key: string, options?: { project?: Project; archived?: boolean }) => {
    const target = this.target(key)
    if (!target) return false
    this.hideSettings()
    const { layout, focused } = this.view.read()
    const group = this.groups().find((p) => p.tabs.ids.includes(key)) ?? this.groups().find((p) => p.key === focused)!
    const controller = group.controller
    if (
      group.tabs.current === key &&
      !controller.read().dashboard &&
      !controller.read().selectionPending &&
      controller.read().selected === target.sessionId &&
      target.sessionId &&
      !controller.sidebar.read().sessions.find((row) => row.id === target.sessionId)?.unread
    )
      return this.focus(controller)
    if (this.computer(controller) === target.id) {
      if (target.sessionId) return controller.selectSearchResult(target.sessionId, options?.archived)
      await controller.openDraft(options?.project)
      return this.active() === controller && !controller.read().selected
    }
    const tabs = followSelection({ ...group.tabs, besideNext: true }, key)
    const accepted = await this.commit(replacePane(layout, { key: group.key, tabs }), group.key, options?.archived)
    if (!accepted) return false
    if (!target.sessionId) await this.active().openDraft(options?.project)
    return true
  }

  /** Dashboard belongs to the window's local computer, including when a remote tab has focus. */
  openDashboard = () => {
    const current = this.active()
    const local =
      this.computer(current) === 'local'
        ? current
        : (this.groups().find((pane) => this.computer(pane.controller) === 'local')?.controller ?? this.root)
    return local.openDashboard()
  }

  private bind(controller: SessionController) {
    controller.paneNavigation = {
      manageExtensions: (harness, folder, query, noMatch) => {
        if (controller === this.active()) this.showExtensions({ harness, folder, query, noMatch })
      },
      redirect: (id) => {
        const key = this.key(controller, id)
        const owner = this.groups().find(
          (p) => p.tabs.ids.includes(key) && this.owner(p.controller) === this.owner(controller)
        )?.controller
        if (owner && owner !== controller) return owner
      },
      focus: () => this.focus(controller),
      active: () => this.active(),
      generation: () => this.navigation,
      received: (sessionId) => {
        const id = this.key(controller, sessionId)
        const draft = this.key(controller)
        const { layout, focused } = this.view.read()
        const group = this.groups().find((p) => p.tabs.ids.includes(draft))
        if (!group || this.groups().some((p) => p.tabs.ids.includes(id))) return
        const tabs = { ...group.tabs, ids: group.tabs.ids.map((tab) => (tab === draft ? id : tab)) }
        if (tabs.current === draft) {
          tabs.current = id
          group.controller.showPane(sessionId)
        }
        this.view.publish({ layout: replacePane(layout, { key: group.key, tabs }), focused })
      },
      begin: () => {
        this.hideSettings()
        const token = this.beginNavigation()
        return () => {
          if (this.navigation === token) return true
          this.beside.delete(controller)
          return false
        }
      },
      selected: () => {
        const pane = this.groups().find((p) => p.controller === controller)
        const { selected, dashboard } = controller.read()
        if (!pane) {
          // A confirmed Dashboard selection can bring a background local computer
          // to the front. Keep the remote tab and its real draft in the strip.
          if (controller === this.root && dashboard) {
            const { layout, focused } = this.view.read()
            const group =
              panes(layout).find((p) => p.tabs.ids.includes(draftTab)) ?? panes(layout).find((p) => p.key === focused)!
            const tabs = followSelection({ ...group.tabs, besideNext: true }, draftTab)
            this.apply(replacePane(layout, { key: group.key, tabs }), group.key, false, controller)
          }
          return
        }
        const besideNext = this.beside.delete(controller) && !selected
        const id = this.key(controller, selected)
        const { layout } = this.view.read()
        const tabs =
          dashboard || id === pane.tabs.current ? pane.tabs : followSelection({ ...pane.tabs, besideNext }, id)
        this.view.publish({ layout: replacePane(layout, { key: pane.key, tabs }), focused: pane.key })
        this.prune()
      },
      leaving: (sessionId) => {
        const draft = this.key(controller)
        const id = this.key(controller, sessionId)
        const { layout, focused } = this.view.read()
        const pane = panes(layout).find((p) => p.tabs.current === id)
        if (!pane) return
        // Deleting or archiving the current Session returns to the launch draft.
        // When another group owns it already, leave that group and its work alone.
        const otherDraft = panes(layout).some((p) => p !== pane && p.tabs.ids.includes(draft))
        const next = otherDraft
          ? withoutTab(layout, pane, id)
          : replacePane(layout, {
              ...pane,
              tabs: pruneSessionTabs(followSelection(pane.tabs, draft), (tab) => tab !== id)
            })
        this.apply(next, panes(next).find((p) => p.key === focused)?.key ?? panes(next)[0]!.key)
        if (pane.key === focused && this.active().read().selected)
          void this.active().requestPaneFocus(this.active().read().selected)
      }
    }
  }

  private prune() {
    const { layout, focused } = this.view.read()
    let next = layout
    for (const pane of panes(layout)) {
      const tabs = pruneSessionTabs(pane.tabs, (id) => {
        const target = this.target(id)
        return !!target && (!target.root.frame.read().connected || this.exists(id))
      })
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

  private apply(layout: Layout, focused: string, archived = false, dashboard?: SessionController) {
    const next = new Map<string, SessionController>()
    const available = new Set(this.controllers.values())
    const created = new Set<SessionController>()
    const preservedDashboards = new Set<SessionController>()
    const groups = panes(layout)
    if (dashboard) {
      next.set(focused, dashboard)
      preservedDashboards.add(dashboard)
    }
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
        (c) => this.key(c, c.read().selected) === pane.tabs.current && !c.read().dashboard
      )
      if (existing) {
        next.set(pane.key, existing)
        available.delete(existing)
      }
    }
    for (const pane of groups) {
      if (next.has(pane.key)) continue
      const preferred = this.controllers.get(pane.key)
      const { root } = this.target(pane.tabs.current)!
      const belongs = (c: SessionController) => this.owner(c).root === root
      let controller =
        preferred && available.has(preferred) && belongs(preferred) ? preferred : [...available].find(belongs)
      if (!controller && ![...next.values()].includes(root)) controller = root
      if (!controller) {
        controller = new SessionController(root.source.createPane!(), root.platform, root)
        this.owners.set(controller, this.owner(root))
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
      const target = this.target(pane.tabs.current)!.sessionId
      const view = controller.read()
      if (created.has(controller) || view.selectionPending || view.selected !== target || view.dashboard)
        controller.showPane(target, archived && pane.key === focused)
    }
    for (const controller of available) {
      if (controller === this.owner(controller).root) {
        // Bound the cache to one history per background computer, and only
        // while its tab still exists. A split still on screen owns its reads.
        const selected = controller.read().selected
        const root = this.owner(controller).root
        const keep =
          selected &&
          !groups.some((p) => this.target(p.tabs.current)?.root === root) &&
          groups.some((p) => p.tabs.ids.includes(this.key(controller, selected)))
        if (!keep && this.computers.has(this.computer(controller))) controller.showPane()
      } else {
        controller.paneNavigation = undefined
        controller.close()
      }
    }
    this.view.publish({ layout, focused })
  }

  private async commit(layout: Layout, focused: string, archived = false) {
    const start = this.view.read()
    const focusedPane = panes(layout).find((p) => p.key === focused)!
    const previousFocusedPane = panes(start.layout).find((p) => p.key === focused)
    const focusedController = this.controllers.get(focused)
    const staysDashboard =
      focusedController?.read().dashboard === true &&
      focusedController.read().selected === undefined &&
      previousFocusedPane?.tabs.current === focusedPane.tabs.current
    const target = this.target(focusedPane.tabs.current)
    if (!target) return false
    const targetSession = staysDashboard ? undefined : target.sessionId
    const operation = ++this.operation
    this.navigation++
    this.switching.publish({ pending: true })
    try {
      const active = this.active()
      const accepted =
        (this.computer(active) === target.id &&
          active.read().selected === targetSession &&
          !active.read().selectionPending) ||
        (await target.root.requestPaneFocus(targetSession))
      if (!accepted || this.operation !== operation || this.view.read() !== start) return false
      this.apply(layout, focused, archived)
      return true
    } finally {
      if (this.operation === operation) this.switching.publish({ pending: false })
    }
  }

  /** A window page also supersedes a pending selection, even though the
   * underlying pane stays mounted and can still receive its work. */
  private beginNavigation() {
    const token = ++this.navigation
    this.operation++
    this.switching.publish({ pending: false })
    return token
  }

  /** Opens Settings beside the focused pane's tabs, or shows its open tab. */
  openSettings = () => {
    this.beginNavigation()
    this.settings.publish({ pane: this.settingsPane() ?? this.view.read().focused, shown: true })
  }

  private showExtensions(extensions: ReturnType<typeof this.settings.read>['extensions']) {
    this.beginNavigation()
    this.settings.publish({ pane: this.settings.read().pane, shown: false, extensions })
  }

  /** Extensions covers the window without adding a tab or selecting an empty draft. */
  openExtensions = () => this.showExtensions({})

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
    this.beginNavigation()
    this.view.publish({ layout, focused: group.key })
    return controller.requestPaneFocus(controller.read().selected)
  }

  place = (id: string, drop: Placement, fromSidebar: boolean) => {
    const { layout, focused } = this.view.read()
    const target = this.target(id)
    if (!target || (drop.direction && !target.root.source.createPane)) return
    if (fromSidebar && (!target.sessionId || !this.exists(id))) return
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
      target: (tab: string) => this.target(tab),
      select: (id: string) => {
        if (id === tabs.current && !controller.read().dashboard) void this.focus(controller)
        else void this.open(id)
      },
      close: (id: string) => {
        const { layout, focused } = this.view.read()
        const pane = panes(layout).find((p) => p.key === key)
        if (!pane || !pane.tabs.ids.includes(id)) return
        const next = withoutTab(layout, pane, id)
        void this.commit(next, panes(next).find((p) => p.key === focused)?.key ?? panes(next)[0]!.key)
      },
      openDraftTab: () => {
        const key = this.key(controller)
        if (!this.groups().some((p) => p.tabs.ids.includes(key))) this.beside.add(controller)
        void this.open(key)
      }
    }
  }
}
