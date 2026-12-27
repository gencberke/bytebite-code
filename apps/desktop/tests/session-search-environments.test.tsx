import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import * as React from 'react'
import { searchEnvironments, type SearchEnvironment } from '@/app/environment-search'
import { useSessionSearch } from '@/app/use-session-search'
import { ViewStore } from '@/app/view-store'
import type { SessionController, SidebarView } from '@/app/session-controller'
import type { SessionSearchSource } from '@/app-source/session-search-source'
import type {
  SessionFindQuery,
  SessionFindResults,
  SessionMessageMatch,
  SessionSearchQuery,
  SessionSearchResults,
  SessionSummary
} from '@/generated/contracts'
import type { SessionSearchResultsView } from '@/components/session-search/session-search-view'

// Vite serves the provider marks' SVG files as URLs.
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
  const globals: Record<string, unknown> = {
    window,
    document: window.document,
    navigator: window.navigator,
    HTMLElement: window.HTMLElement,
    HTMLButtonElement: window.HTMLButtonElement,
    HTMLInputElement: window.HTMLInputElement,
    SVGElement: window.SVGElement,
    Element: window.Element,
    Node: window.Node,
    Document: window.Document,
    DocumentFragment: window.DocumentFragment,
    ShadowRoot: window.ShadowRoot,
    NodeFilter: window.NodeFilter,
    MutationObserver: window.MutationObserver,
    KeyboardEvent: window.KeyboardEvent,
    MouseEvent: window.MouseEvent,
    PointerEvent: window.PointerEvent,
    Event: window.Event,
    CustomEvent: window.CustomEvent,
    FocusEvent: window.FocusEvent,
    DOMRect: window.DOMRect,
    getComputedStyle: window.getComputedStyle.bind(window),
    requestAnimationFrame: window.requestAnimationFrame.bind(window),
    cancelAnimationFrame: window.cancelAnimationFrame.bind(window),
    CSS: { escape: (value: string) => value },
    ResizeObserver: class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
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

function summary(id: string, title = id): SessionSummary {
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
    lastActivityAtMs: 1,
    continuationUnavailableReason: null,
    latestTurnStatus: 'completed',
    latestTurnPreview: null,
    latestModelSelection: { provider: 'Codex', model: 'model', effort: 'high' },
    nextWorkModes: null,
    pendingRequests: 0,
    pendingQuestions: 0,
    queue: { entries: [], paused: false, pauseReason: null }
  }
}

function searchAnswer(
  query: string,
  epoch: string,
  sessions: Array<{ sessionId: string; title: string }>,
  messages: SessionMessageMatch[] = []
): SessionSearchResults {
  return {
    epoch,
    sequence: 1,
    query,
    sessions: sessions.map(({ sessionId, title }) => ({ sessionId, title, titleMatches: [], recentAtMs: 1 })),
    messages
  }
}

function message(sessionId: string, messageId: string, findQuery: string): SessionMessageMatch {
  return {
    sessionId,
    turnId: 'turn',
    messageId,
    textRef: { id: `${messageId}:text`, revision: 'r1' },
    author: 'assistant',
    createdAtMs: 1,
    snippet: `…${findQuery}…`,
    snippetMatches: [],
    findQuery
  }
}

function fakeEnvironment({
  id,
  epoch,
  selected,
  sessions,
  search,
  titles,
  find,
  online
}: {
  id: string
  epoch: string
  selected?: string
  sessions: string[]
  search: SessionSearchSource['search']
  titles?: SessionSearchSource['titles']
  find?: SessionSearchSource['find']
  online?: boolean
}) {
  const listeners = new Set<() => void>()
  const state: {
    selected?: string
    snapshot: { epoch: string }
    timeline?: object
    historyRead?: { pending: boolean; error?: string }
    selectionPending: boolean
  } = { selected, snapshot: { epoch }, selectionPending: false }
  const selectedCalls: string[] = []
  const sidebar = new ViewStore<SidebarView>({
    sessions: sessions.map((sessionId) => summary(sessionId)),
    projects: [],
    readAtMs: {}
  })
  const source: SessionSearchSource = {
    search,
    ...(titles ? { titles } : {}),
    find: find ?? (async () => assert.fail('Unexpected Find'))
  }
  const controller = {
    sidebar,
    source: { sessionSearch: source },
    read: () => state,
    subscribe(listener: () => void) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },
    selectSearchResult: async (sessionId: string) => {
      selectedCalls.push(sessionId)
      state.selected = sessionId
      for (const listener of listeners) listener()
      return true
    }
  } as unknown as SessionController
  const environment: SearchEnvironment = { id, controller, source, online }
  const notify = () => {
    for (const listener of listeners) listener()
  }
  return {
    environment,
    controller,
    source,
    state,
    selectedCalls,
    setSelected(sessionId?: string) {
      state.selected = sessionId
      notify()
    },
    setEpoch(next: string) {
      state.snapshot = { epoch: next }
      notify()
    }
  }
}

test('searchEnvironments searches every computer, keeps the screen controller, and honors a phone narrow', () => {
  const local = fakeEnvironment({
    id: 'local',
    epoch: 'local',
    sessions: [],
    search: async () => assert.fail('No search')
  })
  const remote = fakeEnvironment({
    id: 'grant',
    epoch: 'remote',
    sessions: [],
    search: async () => assert.fail('No search')
  })
  const lists = [
    { id: 'local', controller: local.controller },
    { id: 'grant', controller: remote.controller }
  ]
  const every = searchEnvironments({
    lists,
    currentId: 'local',
    controller: local.controller,
    source: local.source
  })
  assert.deepEqual(
    every.map(({ id, controller, source }) => [id, controller === local.controller, source === local.source]),
    [
      ['local', true, true],
      ['grant', false, false]
    ]
  )
  const narrowed = searchEnvironments({
    lists,
    only: 'grant',
    currentId: 'local',
    controller: local.controller,
    source: local.source
  })
  assert.deepEqual(
    narrowed.map(({ id, controller, source }) => [id, controller === remote.controller, source === remote.source]),
    [['grant', true, true]]
  )
  const stale = searchEnvironments({
    lists,
    only: 'gone',
    currentId: 'local',
    controller: local.controller,
    source: local.source
  })
  assert.deepEqual(
    stale.map(({ id }) => id),
    ['local', 'grant']
  )
  const alone = searchEnvironments({
    lists: [],
    currentId: 'local',
    controller: local.controller,
    source: local.source
  })
  assert.deepEqual(
    alone.map(({ id, controller }) => [id, controller === local.controller]),
    [['local', true]]
  )
})

test('search combines same Session ids from several computers and routes a validated message to its owner', async (t) => {
  const { window, restore } = installDom()
  try {
    const { createRoot } = await import('react-dom/client')
    t.mock.timers.enable({ apis: ['setTimeout'] })
    const localCalls: SessionSearchQuery[] = []
    const remoteCalls: SessionSearchQuery[] = []
    const findCalls: SessionFindQuery[] = []
    const local = fakeEnvironment({
      id: 'local',
      epoch: 'local-epoch',
      selected: 'same',
      sessions: ['same'],
      search: async (query) => {
        localCalls.push(query)
        return searchAnswer(query.query, 'local-epoch', [{ sessionId: 'same', title: 'Local same' }])
      }
    })
    const found: SessionFindResults = {
      epoch: 'remote-epoch',
      sequence: 2,
      sessionId: 'same',
      query: 'remote needle',
      totalMatches: 1,
      target: {
        turnId: 'turn',
        position: { itemId: 'message', occurrence: 0 },
        textRef: { id: 'message:text', revision: 'r1' },
        index: 0
      }
    }
    const remote = fakeEnvironment({
      id: 'grant',
      epoch: 'remote-epoch',
      sessions: ['same'],
      search: async (query) => {
        remoteCalls.push(query)
        return searchAnswer(
          query.query,
          'remote-epoch',
          [{ sessionId: 'same', title: 'Remote same' }],
          [message('same', 'message', 'remote needle')]
        )
      },
      find: async (query) => {
        findCalls.push(query)
        return found
      }
    })
    const picks = new Map<string, string>()
    const targets: Array<{
      environmentId: string
      sessionId: string
      find?: { sessionId: string; hit?: SessionFindResults }
    }> = []
    const finds: SessionFindResults[] = []
    let closes = 0
    let opens = 0
    let search!: ReturnType<typeof useSessionSearch>
    function Harness() {
      search = useSessionSearch({
        controller: local.controller,
        source: local.source,
        environmentId: 'local',
        environments: [local.environment, remote.environment],
        onSelectTarget: (environmentId, sessionId, find) => targets.push({ environmentId, sessionId, find }),
        onClose: () => closes++,
        onOpenSession: () => opens++,
        onFind: (hit) => finds.push(hit),
        picks
      })
      return (
        <output data-ready={String(!!search.result)} data-partial={String(search.partial)}>
          {search.result?.sessions.map((row) => `${row.environmentId}:${row.title}`).join('|') ?? ''}
        </output>
      )
    }
    const root = createRoot(window.document.getElementById('root')!)
    try {
      await React.act(async () => root.render(<Harness />))
      await React.act(async () => search.reset('needle'))
      await React.act(async () => {
        t.mock.timers.tick(200)
      })
      assert.equal(window.document.querySelector('output')?.textContent, 'local:Local same|grant:Remote same')
      assert.equal(window.document.querySelector('output')?.dataset.partial, 'false')
      assert.deepEqual(localCalls, [{ query: 'needle', activeSessionId: 'same', pickedSessionId: null }])
      assert.deepEqual(remoteCalls, [{ query: 'needle', activeSessionId: null, pickedSessionId: null }])

      await React.act(async () => {
        await search.open('same', 'message', 'grant')
      })
      assert.deepEqual(
        targets.map(({ environmentId, sessionId }) => [environmentId, sessionId]),
        [['grant', 'same']]
      )
      assert.equal(finds.length, 0)
      assert.deepEqual(local.selectedCalls, [])
      assert.equal(closes, 1)
      assert.equal(opens, 0)
      assert.equal(picks.get('grant\u0000needle'), 'same')
      assert.equal(picks.get('needle'), undefined)
      assert.equal(findCalls.length, 1)
      assert.equal(findCalls[0]?.sessionId, 'same')
      assert.equal(findCalls[0]?.query, 'remote needle')
      assert.deepEqual(findCalls[0]?.start, { itemId: 'message', occurrence: 0 })
      assert.equal(targets[0]?.find?.sessionId, 'same')
      assert.deepEqual(targets[0]?.find?.hit, found)
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    t.mock.timers.reset()
    restore()
  }
})

test('same Session ids open on their exact owning controller and only another computer uses the router', async (t) => {
  const { window, restore } = installDom()
  try {
    const { createRoot } = await import('react-dom/client')
    t.mock.timers.enable({ apis: ['setTimeout'] })
    const local = fakeEnvironment({
      id: 'local',
      epoch: 'local-epoch',
      selected: 'same',
      sessions: ['same'],
      search: async (query) => searchAnswer(query.query, 'local-epoch', [{ sessionId: 'same', title: 'Local same' }])
    })
    const remote = fakeEnvironment({
      id: 'grant',
      epoch: 'remote-epoch',
      sessions: ['same'],
      search: async (query) => searchAnswer(query.query, 'remote-epoch', [{ sessionId: 'same', title: 'Remote same' }])
    })
    const targets: Array<{ environmentId: string; sessionId: string; find?: unknown }> = []
    const picks = new Map<string, string>()
    let search!: ReturnType<typeof useSessionSearch>
    function Harness() {
      search = useSessionSearch({
        controller: local.controller,
        source: local.source,
        environmentId: 'local',
        environments: [local.environment, remote.environment],
        onSelectTarget: (environmentId, sessionId, find) => targets.push({ environmentId, sessionId, find }),
        onClose() {},
        onFind: async () => assert.fail('No Find for a title'),
        picks
      })
      return <output>{search.result?.environments.map((row) => row.environmentId).join('|') ?? ''}</output>
    }
    const root = createRoot(window.document.getElementById('root')!)
    try {
      await React.act(async () => root.render(<Harness />))
      await React.act(async () => search.reset('needle'))
      await React.act(async () => {
        t.mock.timers.tick(200)
      })
      await React.act(async () => {
        await search.open('same', undefined, 'local')
      })
      assert.deepEqual(local.selectedCalls, ['same'])
      assert.deepEqual(targets, [])
      assert.equal(picks.get('needle'), 'same')

      await React.act(async () => search.reset('needle'))
      await React.act(async () => {
        t.mock.timers.tick(200)
      })
      await React.act(async () => {
        await search.open('same', undefined, 'grant')
      })
      assert.deepEqual(local.selectedCalls, ['same'])
      assert.equal(remote.selectedCalls.length, 0)
      assert.deepEqual(
        targets.map(({ environmentId, sessionId, find }) => [environmentId, sessionId, find]),
        [['grant', 'same', undefined]]
      )
      assert.equal(picks.get('grant\u0000needle'), 'same')
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    t.mock.timers.reset()
    restore()
  }
})

test('a failed or offline computer never blocks another computer or hides its results', async (t) => {
  const { window, restore } = installDom()
  try {
    const { createRoot } = await import('react-dom/client')
    t.mock.timers.enable({ apis: ['setTimeout'] })
    let failedCalls = 0
    let offlineCalls = 0
    const local = fakeEnvironment({
      id: 'local',
      epoch: 'local-epoch',
      selected: 'same',
      sessions: ['same'],
      search: async (query) => searchAnswer(query.query, 'local-epoch', [{ sessionId: 'same', title: 'Still here' }])
    })
    const failing = fakeEnvironment({
      id: 'failing',
      epoch: 'failing-epoch',
      sessions: [],
      search: async () => {
        failedCalls++
        throw new Error('Host did not answer')
      }
    })
    const offline = fakeEnvironment({
      id: 'offline',
      epoch: 'offline-epoch',
      sessions: [],
      online: false,
      search: async () => {
        offlineCalls++
        return searchAnswer('', 'offline-epoch', [])
      }
    })
    let search!: ReturnType<typeof useSessionSearch>
    const picks = new Map<string, string>()
    function Harness() {
      search = useSessionSearch({
        controller: local.controller,
        source: local.source,
        environmentId: 'local',
        environments: [local.environment, failing.environment, offline.environment],
        onClose() {},
        onFind() {},
        picks
      })
      return (
        <output data-failed={String(search.failed)}>
          {search.result?.sessions.map((row) => row.title).join('|') ?? ''}
        </output>
      )
    }
    const root = createRoot(window.document.getElementById('root')!)
    try {
      await React.act(async () => root.render(<Harness />))
      await React.act(async () => search.reset('needle'))
      await React.act(async () => {
        t.mock.timers.tick(200)
      })
      assert.equal(window.document.querySelector('output')?.textContent, 'Still here')
      assert.equal(window.document.querySelector('output')?.dataset.failed, 'false')
      assert.deepEqual(search.result?.failedEnvironmentIds, ['failing', 'offline'])
      assert.equal(failedCalls, 1)
      assert.equal(offlineCalls, 0)
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    t.mock.timers.reset()
    restore()
  }
})

test('a slow computer leaves another computer readable while the palette keeps searching', async (t) => {
  const { window, restore } = installDom()
  try {
    const { createRoot } = await import('react-dom/client')
    t.mock.timers.enable({ apis: ['setTimeout'] })
    const local = fakeEnvironment({
      id: 'local',
      epoch: 'local-epoch',
      selected: 'same',
      sessions: ['same'],
      search: async (query) => searchAnswer(query.query, 'local-epoch', [{ sessionId: 'same', title: 'Already here' }])
    })
    const remote = fakeEnvironment({
      id: 'grant',
      epoch: 'remote-epoch',
      sessions: [],
      search: () => new Promise<SessionSearchResults>(() => {})
    })
    let search!: ReturnType<typeof useSessionSearch>
    const picks = new Map<string, string>()
    function Harness() {
      search = useSessionSearch({
        controller: local.controller,
        source: local.source,
        environmentId: 'local',
        environments: [local.environment, remote.environment],
        onClose() {},
        onFind() {},
        picks
      })
      return (
        <output data-partial={String(search.partial)}>
          {search.result?.sessions.map((row) => row.title).join('|') ?? ''}
        </output>
      )
    }
    const root = createRoot(window.document.getElementById('root')!)
    try {
      await React.act(async () => root.render(<Harness />))
      await React.act(async () => search.reset('needle'))
      await React.act(async () => {
        t.mock.timers.tick(200)
      })
      assert.equal(window.document.querySelector('output')?.textContent, 'Already here')
      assert.equal(window.document.querySelector('output')?.dataset.partial, 'true')
      assert.equal(search.failed, false)
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    t.mock.timers.reset()
    restore()
  }
})

test('the palette keeps same-id results distinct, labels their computers, and opens each by keyboard or click', async () => {
  const { window, restore } = installDom()
  try {
    const { createRoot } = await import('react-dom/client')
    const { SessionSearchPanel } = await import('../src/components/session-search/session-search-panel')
    const opened: Array<[string, string | undefined, string | undefined]> = []
    const results: SessionSearchResultsView = {
      kind: 'results',
      sessions: [
        {
          environmentId: 'local',
          sessionId: 'same',
          title: 'Local same',
          titleMatches: [],
          provider: { name: 'Codex' },
          project: { id: 'local', name: 'Local project' },
          state: 'working',
          timeLabel: 'now',
          device: { name: 'This Mac', kind: 'laptop', online: true }
        },
        {
          environmentId: 'grant',
          sessionId: 'same',
          title: 'Remote same',
          titleMatches: [],
          provider: { name: 'Codex' },
          project: { id: 'remote', name: 'Remote project' },
          state: 'done',
          timeLabel: '2m',
          device: { name: 'Office PC', kind: 'desktop', online: true }
        }
      ],
      messages: []
    }
    const root = createRoot(window.document.getElementById('root')!)
    try {
      await React.act(async () =>
        root.render(
          <SessionSearchPanel
            query="needle"
            onQueryChange={() => {}}
            results={results}
            onOpen={(sessionId, messageId, environmentId) => opened.push([sessionId, messageId, environmentId])}
          />
        )
      )
      const body = window.document.body.textContent ?? ''
      assert.match(body, /Local same/)
      assert.match(body, /Remote same/)
      assert.match(body, /This Mac/)
      assert.match(body, /Office PC/)
      const items = [...window.document.querySelectorAll('[cmdk-item]')]
      assert.equal(items.length, 2)
      const input = window.document.querySelector<HTMLInputElement>('input[aria-label^="Search sessions"]')!
      input.focus()
      await React.act(async () => {
        input.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }))
      })
      await React.act(async () => {
        input.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
      })
      assert.equal(opened.length, 1)
      assert.equal(opened[0]?.[0], 'same')
      assert.ok(opened[0]?.[2] === 'local' || opened[0]?.[2] === 'grant')
      for (const item of items) {
        await React.act(async () => {
          item.dispatchEvent(new window.MouseEvent('click', { bubbles: true, cancelable: true }))
        })
      }
      assert.deepEqual([...new Set(opened.map(([, , environmentId]) => environmentId))].sort(), ['grant', 'local'])
    } finally {
      await React.act(async () => root.unmount())
    }

    const extra = window.document.createElement('div')
    extra.id = 'extra'
    window.document.body.append(extra)
    const unavailableRoot = createRoot(extra)
    try {
      await React.act(async () =>
        unavailableRoot.render(
          <SessionSearchPanel
            query="needle"
            onQueryChange={() => {}}
            results={{ kind: 'results', sessions: [], messages: [], unavailable: ['Office PC'] }}
            onOpen={() => {}}
          />
        )
      )
      assert.match(extra.textContent ?? '', /Could not search Office PC\./)
    } finally {
      await React.act(async () => unavailableRoot.unmount())
      extra.remove()
    }
  } finally {
    restore()
  }
})
