import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { RemotePeer } from '../src/remote-source/peer'
import type { SessionSummary } from '../src/generated/contracts'

const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href

// Vite serves the provider marks' SVG files as URLs.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

test('a phone opens a read-only notification and starts in the chosen remote project without changing local preferences', async () => {
  const { window } = new JSDOM('<!doctype html><div id="root" data-remote-web></div>', {
    url: 'http://localhost/',
    pretendToBeVisual: true
  })
  const { document } = window
  class ObserverStub {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  window.HTMLElement.prototype.scrollTo = () => {}
  window.HTMLElement.prototype.scrollIntoView = () => {}
  window.matchMedia = ((query: string) => ({
    matches: query === '(max-width: 700px)',
    media: query,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {}
  })) as unknown as typeof window.matchMedia
  document.documentElement.dataset.motion = 'reduced'
  const globals = {
    window,
    document,
    navigator: window.navigator,
    HTMLElement: window.HTMLElement,
    HTMLButtonElement: window.HTMLButtonElement,
    HTMLInputElement: window.HTMLInputElement,
    HTMLFormElement: window.HTMLFormElement,
    HTMLTextAreaElement: window.HTMLTextAreaElement,
    Element: window.Element,
    Node: window.Node,
    NodeFilter: window.NodeFilter,
    Document: window.Document,
    DocumentFragment: window.DocumentFragment,
    ShadowRoot: window.ShadowRoot,
    Event: window.Event,
    CustomEvent: window.CustomEvent,
    AbortController: window.AbortController,
    KeyboardEvent: window.KeyboardEvent,
    DOMRect: window.DOMRect,
    SVGElement: window.SVGElement,
    CSSStyleSheet: class {
      replaceSync() {}
    },
    customElements: window.customElements,
    IntersectionObserver: ObserverStub,
    MutationObserver: window.MutationObserver,
    ResizeObserver: ObserverStub,
    getComputedStyle: window.getComputedStyle.bind(window),
    requestAnimationFrame: window.requestAnimationFrame.bind(window),
    cancelAnimationFrame: window.cancelAnimationFrame.bind(window),
    IS_REACT_ACT_ENVIRONMENT: true
  }
  const saved = Object.keys(globals).map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const)
  for (const [name, value] of Object.entries(globals)) {
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { ConnectedWorkspace } = await import('../src/screens/connected-workspace')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { sessionSummary, settle } = (await import(harnessUrl)) as {
    sessionSummary(id: string, patch: Partial<SessionSummary>): SessionSummary
    settle(): Promise<void>
  }
  const project = { id: 'project', name: 'Project', root: 'Code', position: 0, pinned: false }
  const summary = sessionSummary('target', { projectId: project.id, title: 'Notification target', unread: false })
  const other = { ...project, id: 'other', name: 'Another project', root: 'Other' }
  const otherSession = sessionSummary('other-session', {
    projectId: other.id,
    workspace: other.root,
    unread: false,
    lastActivityAtMs: 0
  })
  const archived = sessionSummary('archive', {
    title: 'Archived conversation',
    projectId: project.id,
    unread: true,
    archive: { archivedAtMs: 12, reason: 'manual' }
  })
  const stamp = { epoch: 'host', sequence: 1 }
  const calls: string[] = []
  const templates: string[] = []
  let sessions = [summary, otherSession]
  const peer: RemotePeer = {
    hostId: 'host',
    deviceId: 'device',
    accountId: 'account',
    grantId: 'grant',
    label: 'Host',
    cursor: 'first',
    online: true,
    scopes: ['read'],
    io: async () => assert.fail('Unexpected file access'),
    async agent(call) {
      calls.push(call.kind === 'overview' && call.archived ? 'archive' : call.kind)
      if (call.kind === 'overview')
        return {
          kind: 'overview',
          ...stamp,
          projects: [project, other],
          sessions: call.archived ? [archived] : sessions,
          nextOffset: null
        }
      if (call.kind === 'launchProviders') {
        const providers = ['Codex', 'Claude', 'Antigravity', 'OpenCode'].map((provider, i) => ({
          name: provider,
          provider,
          current: i === 0,
          catalog:
            i === 3
              ? null
              : {
                  sessionId: call.sessionId,
                  provider,
                  revision: 'r' + (i + 1),
                  selection: { provider, model: provider + ' model', effort: null },
                  models: [{ id: provider + ' model', label: provider + ' model', efforts: [], isDefault: true }],
                  editable: true,
                  truncated: false
                }
        }))
        return { kind: 'launchProviders', revision: 'r1', providers }
      }
      if (call.kind === 'sessionView') {
        templates.push(call.sessionId)
        const row = [archived, ...sessions].find((row) => row.id === call.sessionId)
        assert.ok(row)
        return {
          kind: 'sessionView',
          revision: 'r1',
          activity: 'a1',
          template: { folder: row.workspace, provider: row.provider, model: 'model', mode: 'Default' },
          control: {
            ...stamp,
            sessionId: row.id,
            summary: row,
            latestTurn: null,
            runtimePresent: false,
            pendingRequests: []
          }
        }
      }
      if (call.kind === 'timeline')
        return {
          kind: 'timeline',
          page: {
            ...stamp,
            sessionId: call.sessionId,
            parentId: null,
            collectionRevision: null,
            entries: [],
            beforeCursor: null,
            afterCursor: null,
            hasOlder: false,
            hasNewer: false
          }
        }
      throw new Error('Unexpected host call')
    }
  }
  const root = createRoot(document.getElementById('root')!)
  const render = async (target?: string, connection = peer) => {
    await React.act(async () =>
      root.render(
        <TooltipProvider>
          <ConnectedWorkspace peer={connection} initialSessionId={target} />
        </TooltipProvider>
      )
    )
    await React.act(async () => {
      await settle()
    })
    // The list opens by activity. This flow starts from the Project groups.
    const byActivity = document.querySelector<HTMLElement>('button[aria-label="Activity view"][aria-pressed="true"]')
    if (byActivity)
      await React.act(async () =>
        document.querySelector<HTMLButtonElement>('button[aria-label="Projects view"]')!.click()
      )
  }
  try {
    window.localStorage.setItem('bytebite.lastProject', 'local-only')
    await render()
    assert.ok(document.querySelector('[data-session-row-id="target"]'))
    assert.ok(document.querySelector('[data-slot="main-frame"][inert]'))
    for (const label of [
      'Add project',
      'Project actions: Project',
      'New session in Project',
      'New session without a project'
    ]) {
      assert.equal(document.querySelector('button[aria-label="' + label + '"]'), null, label)
    }
    assert.equal(calls.includes('sessionView'), false)
    await render(summary.id)
    assert.ok(calls.includes('sessionView'))
    assert.ok(document.querySelector('[data-slot="main-frame"]:not([inert])'))
    assert.ok(document.querySelector('[data-slot="frame-bar"]')?.textContent?.includes(summary.title))
    assert.ok(!(document.activeElement instanceof window.HTMLTextAreaElement))
    assert.equal(window.localStorage.getItem('bytebite.lastProject'), 'local-only')
    await render(undefined, { ...peer, grantId: 'browse-archive', scopes: ['read', 'operate'] })
    assert.equal(calls.includes('archive'), false)
    const archive = document.querySelector<HTMLButtonElement>('button[aria-label="Archived"]')
    assert.ok(archive)
    await React.act(async () => archive.click())
    const history = document.querySelector<HTMLElement>('[role="button"][aria-label="Archived conversation"]')
    assert.ok(history)
    assert.equal(document.querySelector('button[aria-label^="Restore"]'), null)
    await React.act(async () => history.click())
    await React.act(async () => {
      await settle()
    })
    assert.ok(document.querySelector('[data-slot="main-frame"]:not([inert])'))
    assert.ok(document.querySelector('[data-slot="frame-bar"]')?.textContent?.includes(archived.title))
    assert.equal(calls.includes('markRead'), false)
    assert.equal(document.querySelector('button[aria-label^="Restore"]'), null)
    // The newest Session belongs to its parent. It cannot supply the new draft's settings.
    const child = sessionSummary('delegated', {
      title: 'Private subtask',
      projectId: other.id,
      workspace: 'Child workspace',
      createdAtMs: otherSession.createdAtMs + 1,
      delegatedBy: { parentSessionId: otherSession.id, taskId: 'task' }
    })
    sessions = [summary, otherSession, child]
    await render(undefined, {
      ...peer,
      grantId: 'with-control',
      scopes: ['read', 'operate'],
      features: ['catalog', 'sessionControls', 'launchProviders']
    })
    const start = document.querySelector<HTMLButtonElement>('button[aria-label="New session in Another project"]')
    assert.ok(start)
    await React.act(async () => {
      start.click()
      await settle()
    })
    await React.act(async () => {
      await settle()
    })
    assert.ok(
      document.querySelector('[data-slot="main-frame"]:not([inert])'),
      'the new launch stays open after changing hosts'
    )
    assert.equal(templates.at(-1), otherSession.id)
    const picker = document.querySelector<HTMLButtonElement>('button[aria-label="Choose project and session settings"]')
    assert.ok(picker)
    assert.equal(picker.textContent, other.root)
    await React.act(async () => picker.click())
    const options = [...document.querySelectorAll('[role="option"]')].map((item) => item.textContent)
    assert.ok(options.some((label) => label?.includes(otherSession.title)))
    assert.ok(!options.some((label) => label?.includes(child.title)))
    // A closing menu gives focus back on a timer. Opening the next one before that would close it.
    await React.act(async () => {
      picker.click()
      await new Promise((resolve) => window.setTimeout(resolve, 20))
    })
    assert.equal(window.localStorage.getItem('bytebite.lastProject'), 'local-only')

    const models = document.querySelector<HTMLButtonElement>('button[data-model-picker]')
    assert.ok(models)
    await React.act(async () => models.click())
    const choices = [...document.querySelectorAll<HTMLButtonElement>('[aria-label="Harness"] button')]
    assert.equal(choices.length, 4)
    assert.equal(choices[3]?.getAttribute('aria-disabled'), 'true')
    await React.act(async () => choices[1]!.click())
    assert.equal(models.getAttribute('aria-label'), 'Model and options, Claude')
    assert.match(models.textContent ?? '', /Claude model/)
    await React.act(async () => models.click())

    const openNew = async (label?: string) => {
      if (document.querySelector('[data-mobile-page="session"]')) {
        const sidebar = document.querySelector<HTMLButtonElement>('button[aria-label="Back to sessions"]')
        assert.ok(sidebar)
        await React.act(async () => sidebar.click())
      }
      const button = label
        ? document.querySelector<HTMLButtonElement>('button[aria-label="' + label + '"]')
        : document.querySelector<HTMLButtonElement>('button[aria-label="New session"]')
      assert.ok(button)
      await React.act(async () => {
        button.click()
        await settle()
      })
    }
    templates.length = 0
    await openNew('New session in Another project')
    await openNew()
    assert.deepEqual(templates, [otherSession.id, otherSession.id])

    // Pair before any sessions exist. The mobile list must not pin the
    // working template or reuse the first review on a later explicit open.
    const phone: RemotePeer = { ...peer, grantId: 'empty-host', scopes: ['read', 'operate'] }
    sessions = []
    templates.length = 0
    await render(undefined, phone)
    sessions = [{ ...summary, latestTurnStatus: 'working' }]
    await render(undefined, { ...phone, cursor: 'working' })
    sessions = [{ ...summary, workspace: 'Settled' }]
    await render(undefined, { ...phone, cursor: 'settled' })
    assert.deepEqual(templates, [])
    await openNew()
    const review = () => document.querySelector('button[aria-label="Choose project and session settings"]')?.textContent
    assert.equal(review(), 'Settled')
    sessions = [{ ...summary, workspace: 'Updated' }, otherSession]
    await render(undefined, { ...phone, cursor: 'updated' })
    assert.equal(review(), 'Settled')
    await openNew()
    assert.equal(review(), 'Updated')
    await openNew('New session in Another project')
    assert.equal(review(), other.root)
    assert.deepEqual(templates, [summary.id, summary.id, otherSession.id])

    // The same window remembers the chosen template. A new controller can
    // restore the draft text but must ask where to send it.
    const message = () => {
      const field = document.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')
      assert.ok(field)
      return field
    }
    const text = 'Only for the other project'
    await React.act(async () => {
      const field = message()
      Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, 'value')!.set!.call(field, text)
      field.dispatchEvent(new window.Event('input', { bubbles: true }))
    })
    await openNew()
    assert.equal(review(), other.root)
    assert.equal(message().value, text)
    await render(undefined, peer)
    sessions = [{ ...summary, createdAtMs: otherSession.createdAtMs + 1 }, otherSession]
    templates.length = 0
    await render(undefined, phone)
    await openNew()
    assert.equal(message().value, text)
    assert.deepEqual(templates, [])
    await React.act(async () => {
      message().dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
      await settle()
    })
    assert.equal(calls.includes('start'), false)
    await openNew('New session in Another project')
    assert.equal(review(), other.root)
    assert.equal(message().value, text)
    assert.equal(message().readOnly, false)
    assert.deepEqual(templates, [otherSession.id])
  } finally {
    await React.act(async () => root.unmount())
    window.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})
