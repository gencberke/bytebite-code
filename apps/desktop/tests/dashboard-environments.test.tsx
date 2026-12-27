import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import * as React from 'react'
import { EnvironmentLists } from '@/app/environment-lists'
import type { SessionController, SidebarView } from '@/app/session-controller'
import { ViewStore } from '@/app/view-store'
import type { DashboardSource } from '@/app-source/dashboard-source'
import type { ProviderState } from '@/app-source/provider-source'
import type { EnvironmentMenu } from '@/components/remote/environment'
import type { DashboardQuery, Project, SessionSummary } from '@/generated/contracts'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

function installDom() {
  const dom = new JSDOM('<!doctype html><html><body><div id="root"></div></body></html>', {
    url: 'http://localhost/',
    pretendToBeVisual: true
  })
  const window = dom.window
  window.HTMLElement.prototype.scrollIntoView = function () {}
  window.HTMLElement.prototype.scrollTo = function () {}
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {}
  })) as unknown as typeof window.matchMedia
  window.document.hasFocus = () => true
  Object.defineProperty(window.document, 'visibilityState', { configurable: true, get: () => 'visible' })
  class Observer {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  const globals: Record<string, unknown> = {
    window,
    document: window.document,
    navigator: window.navigator,
    HTMLElement: window.HTMLElement,
    HTMLButtonElement: window.HTMLButtonElement,
    HTMLFormElement: window.HTMLFormElement,
    HTMLInputElement: window.HTMLInputElement,
    HTMLSelectElement: window.HTMLSelectElement,
    HTMLTextAreaElement: window.HTMLTextAreaElement,
    SVGElement: window.SVGElement,
    Element: window.Element,
    Node: window.Node,
    Document: window.Document,
    DocumentFragment: window.DocumentFragment,
    ShadowRoot: window.ShadowRoot,
    NodeFilter: window.NodeFilter,
    MutationObserver: window.MutationObserver,
    Event: window.Event,
    CustomEvent: window.CustomEvent,
    MouseEvent: window.MouseEvent,
    PointerEvent: window.PointerEvent,
    KeyboardEvent: window.KeyboardEvent,
    FocusEvent: window.FocusEvent,
    DOMRect: window.DOMRect,
    getComputedStyle: window.getComputedStyle.bind(window),
    requestAnimationFrame: window.requestAnimationFrame.bind(window),
    cancelAnimationFrame: window.cancelAnimationFrame.bind(window),
    CSS: { escape: (value: string) => value },
    ResizeObserver: Observer,
    IntersectionObserver: Observer,
    IS_REACT_ACT_ENVIRONMENT: true
  }
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of Object.entries(globals)) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const restore = () => {
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
  return { window, restore }
}

function project(id: string, name: string): Project {
  return { id, name, root: `/workspace/${name}`, pinned: false, position: 0 }
}

function session(id: string, title: string, patch: Partial<SessionSummary> = {}): SessionSummary {
  return {
    id,
    title,
    workspace: '/workspace',
    projectId: null,
    pinned: false,
    unread: false,
    provider: 'Codex',
    providerInstance: 'default',
    providerConversationReference: `native-${id}`,
    createdAtMs: 1,
    lastActivityAtMs: Date.now(),
    continuationUnavailableReason: null,
    latestTurnStatus: 'completed',
    latestTurnPreview: null,
    latestModelSelection: { provider: 'Codex', model: 'model', effort: 'high' },
    nextWorkModes: null,
    pendingRequests: 0,
    pendingQuestions: 0,
    queue: { entries: [], paused: false, pauseReason: null },
    ...patch
  }
}

function fakeController(sessions: SessionSummary[], projects: Project[], draftScope?: string) {
  const sidebar = new ViewStore<SidebarView>({ sessions, projects, readAtMs: {} })
  const listeners = new Set<() => void>()
  const controller = {
    sidebar,
    read: () => ({}),
    subscribe(listener: () => void) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },
    frame: { read: () => ({ dashboard: true, storage: null }) },
    actionError: undefined,
    dismissActionError() {},
    watchUsageLimits: () => () => {},
    commandId: () => 'command',
    source: {
      draftScope,
      submit: async () => ({ accepted: true })
    }
  } as unknown as SessionController
  return { controller, sidebar }
}

const providers = {
  selectedId: 'claude',
  instances: [
    {
      id: 'claude',
      provider: 'Claude',
      name: 'Claude',
      command: 'claude',
      configDirectory: '',
      status: 'ready',
      version: '1',
      models: [{ id: 'sonnet', label: 'Sonnet', defaultEffort: 'medium', efforts: ['medium'] }],
      catalogStale: false,
      reason: null,
      dashboardGeneration: true,
      capabilities: { steer: false, questions: false, plan: false }
    }
  ],
  usageLimits: []
} as unknown as ProviderState

test('Dashboard rows show every computer and route each Session to its exact controller without mixing local summaries', async () => {
  const { window, restore } = installDom()
  try {
    const { createRoot } = await import('react-dom/client')
    const { DashboardScreen } = await import('../src/screens/dashboard-screen')
    const { EnvironmentContext } = await import('../src/components/remote/environment')
    const { EnvironmentListsContext } = await import('../src/app/environment-lists')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')

    const local = fakeController(
      [
        session('same', 'Local same', {
          projectId: 'shared',
          latestTurnStatus: 'working',
          latestTurnPreview: 'local preview'
        })
      ],
      [project('shared', 'Local Project')]
    )
    const remote = fakeController(
      [
        session('same', 'Remote same', {
          projectId: 'shared',
          latestTurnStatus: 'completed',
          unread: true,
          pendingRequests: 1,
          latestTurnPreview: 'remote secret'
        })
      ],
      [project('shared', 'Remote Project')],
      'remote:grant'
    )
    const requests: DashboardQuery[] = []
    let usageReads = 0
    const source: DashboardSource = {
      usage: async () => {
        usageReads++
        throw new Error('Usage unavailable')
      },
      request: async (query) => {
        requests.push(query)
        return { usedNotes: [], answer: '', recaps: [], suggestions: [], draft: '' }
      },
      cancel: async () => {}
    }
    const lists = new EnvironmentLists()
    lists.register({ id: 'local', controller: local.controller, open() {}, draft() {} })
    lists.register({ id: 'grant', controller: remote.controller, open() {}, draft() {} })
    const menu: EnvironmentMenu = {
      id: 'grant',
      name: 'Office PC',
      kind: 'desktop',
      busy: false,
      computers: [
        { id: 'local', name: 'MacBook', kind: 'laptop', online: true, selected: false },
        { id: 'grant', name: 'Office PC', kind: 'desktop', online: true, selected: true }
      ],
      onShow() {},
      onSelect() {},
      onManage() {}
    }
    window.localStorage.setItem(
      'bytebite.dashboard.default',
      JSON.stringify({
        layout: 'overview',
        model: JSON.stringify(['claude', 'sonnet']),
        interval: 5,
        notes: [],
        recaps: {},
        suggestions: [],
        lastAttempt: 0
      })
    )
    const selected: string[] = []
    const targets: Array<{ controller: SessionController; id: string }> = []
    const root = createRoot(window.document.getElementById('root')!)
    try {
      await React.act(async () => {
        root.render(
          <TooltipProvider>
            <EnvironmentContext.Provider value={menu}>
              <EnvironmentListsContext.Provider value={lists}>
                <DashboardScreen
                  controller={local.controller}
                  source={source}
                  providers={providers}
                  covered={false}
                  onSelect={(id) => selected.push(id)}
                  onSelectTarget={(controller, id) => targets.push({ controller, id })}
                />
              </EnvironmentListsContext.Provider>
            </EnvironmentContext.Provider>
          </TooltipProvider>
        )
      })
      for (let i = 0; i < 20 && !requests.length; i++)
        await React.act(async () => {
          await new Promise((resolve) => window.setTimeout(resolve, 10))
        })

      const sessions = window.document.querySelector('section[aria-label="Sessions"]')!
      const buttons = [...sessions.querySelectorAll<HTMLButtonElement>('[data-slot="row-button"]')]
      const localRow = buttons.find((button) => button.textContent?.includes('Local same'))
      const remoteRow = buttons.find((button) => button.textContent?.includes('Remote same'))
      assert.ok(localRow)
      assert.ok(remoteRow)
      assert.match(localRow.textContent ?? '', /MacBook/)
      assert.match(localRow.textContent ?? '', /Local Project/)
      assert.match(remoteRow.textContent ?? '', /Office PC/)
      assert.match(remoteRow.textContent ?? '', /Remote Project/)
      assert.match(localRow.querySelector('[data-slot="session-state-icon"]')?.textContent ?? '', /Working/)
      assert.match(remoteRow.querySelector('[data-slot="session-state-icon"]')?.textContent ?? '', /Needs approval/)

      const projects = window.document.querySelector('section[aria-label="Projects"]')!
      assert.match(projects.textContent ?? '', /Local Project/)
      assert.doesNotMatch(projects.textContent ?? '', /Remote Project/)
      const recent = window.document.querySelector('[aria-label="Recent work"]')
      assert.ok(recent)
      assert.doesNotMatch(recent.textContent ?? '', /Remote same/)
      assert.doesNotMatch(recent.textContent ?? '', /Remote Project/)

      assert.ok(requests.length >= 1)
      assert.match(requests[0]!.input, /Local Project/)
      assert.doesNotMatch(requests[0]!.input, /Remote Project/)
      assert.doesNotMatch(requests[0]!.input, /Remote same/)
      assert.doesNotMatch(requests[0]!.input, /remote secret/)
      const input = JSON.parse(requests[0]!.input) as {
        projects: Array<{ projectId: string; name: string; sessions: Array<{ title: string }> }>
      }
      assert.deepEqual(
        input.projects.map((entry) => [entry.projectId, entry.name, entry.sessions.map((row) => row.title)]),
        [['shared', 'Local Project', ['Local same']]]
      )
      assert.ok(usageReads >= 1)

      await React.act(async () => {
        localRow.click()
      })
      assert.deepEqual(selected, ['same'])
      assert.equal(targets.length, 0)
      await React.act(async () => {
        remoteRow.click()
      })
      assert.deepEqual(selected, ['same'])
      assert.equal(targets.length, 1)
      assert.equal(targets[0]?.controller, remote.controller)
      assert.equal(targets[0]?.id, 'same')

      const targetButton = window.document.querySelector<HTMLButtonElement>('button[title="Choose a session"]')!
      assert.equal(targetButton.disabled, false)
      await React.act(async () => targetButton.click())
      const targetSelect = window.document.querySelector<HTMLSelectElement>('select[aria-label="Target session"]')!
      const options = [...targetSelect.options].map((option) => [option.value, option.textContent])
      assert.equal(options.filter(([value]) => value === 'same').length, 1)
      const localOption = options.find(([value]) => value === 'same')!
      assert.match(localOption[1] ?? '', /Local same/)
      assert.doesNotMatch(localOption[1] ?? '', /Remote same/)
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    restore()
  }
})

test('one computer keeps the Dashboard appearance without device labels', async () => {
  const { window, restore } = installDom()
  try {
    const { createRoot } = await import('react-dom/client')
    const { DashboardScreen } = await import('../src/screens/dashboard-screen')
    const { EnvironmentContext } = await import('../src/components/remote/environment')
    const { EnvironmentListsContext } = await import('../src/app/environment-lists')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const local = fakeController([session('only', 'Only local', { projectId: 'p' })], [project('p', 'Local Project')])
    const lists = new EnvironmentLists()
    lists.register({ id: 'local', controller: local.controller, open() {}, draft() {} })
    const menu: EnvironmentMenu = {
      id: 'local',
      name: 'MacBook',
      kind: 'laptop',
      busy: false,
      computers: [{ id: 'local', name: 'MacBook', kind: 'laptop', online: true, selected: true }],
      onShow() {},
      onSelect() {},
      onManage() {}
    }
    const source: DashboardSource = {
      usage: async () => {
        throw new Error('Usage unavailable')
      },
      request: async () => assert.fail('One-device Dashboard must not request without a model'),
      cancel: async () => {}
    }
    const root = createRoot(window.document.getElementById('root')!)
    try {
      await React.act(async () => {
        root.render(
          <TooltipProvider>
            <EnvironmentContext.Provider value={menu}>
              <EnvironmentListsContext.Provider value={lists}>
                <DashboardScreen
                  controller={local.controller}
                  source={source}
                  providers={undefined}
                  covered={false}
                  onSelect={() => {}}
                />
              </EnvironmentListsContext.Provider>
            </EnvironmentContext.Provider>
          </TooltipProvider>
        )
      })
      const sessions = window.document.querySelector('section[aria-label="Sessions"]')!
      assert.match(sessions.textContent ?? '', /Only local/)
      assert.doesNotMatch(sessions.textContent ?? '', /MacBook/)
      assert.equal(sessions.querySelector('[data-slot="dashboard-device"]'), null)

      // A connection may appear or be revoked while this very Dashboard is open.
      // Its rows must change immediately without waiting for the next minute.
      const office = fakeController([session('only', 'Private office title')], [], 'office')
      let revoke!: () => void
      await React.act(async () => {
        revoke = lists.register({ id: 'office', controller: office.controller, open() {}, draft() {} })
      })
      const current = () => window.document.querySelector('section[aria-label="Sessions"]')?.textContent ?? ''
      assert.match(current(), /Only local/)
      assert.match(current(), /Private office title/)
      await React.act(async () => revoke())
      assert.doesNotMatch(current(), /Private office title/)
      assert.match(current(), /Only local/)
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    restore()
  }
})
