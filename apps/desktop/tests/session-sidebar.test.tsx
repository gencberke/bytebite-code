import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { Project, SessionSummary } from '../src/generated/contracts'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

const project = (id: string, position: number, pinned = false): Project => ({
  id,
  name: id,
  pinned,
  position,
  root: `/workspace/${id}`
})

const session = (id: string, projectId: string | null, createdAtMs: number, pinned = false): SessionSummary => ({
  id,
  projectId,
  title: id,
  provider: 'Codex',
  providerInstance: 'default',
  workspace: '/workspace',
  pinned,
  unread: false,
  queue: { entries: [], paused: false, pauseReason: null },
  providerConversationReference: null,
  nextWorkModes: null,
  createdAtMs,
  lastActivityAtMs: 0,
  continuationUnavailableReason: null,
  latestTurnStatus: 'completed',
  latestTurnPreview: null,
  latestModelSelection: { provider: 'Codex', model: 'example-model', effort: null },
  pendingRequests: 0,
  pendingQuestions: 0
})

test('a read Done mark fades on the clock without preparing menus, and a selected Session opens its group', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const { window } = dom
  const globals = {
    window,
    document: window.document,
    navigator: window.navigator,
    HTMLElement: window.HTMLElement,
    Element: window.Element,
    Node: window.Node,
    MutationObserver: window.MutationObserver,
    CustomEvent: window.CustomEvent,
    getComputedStyle: window.getComputedStyle.bind(window),
    IS_REACT_ACT_ENVIRONMENT: true
  }
  const saved = Object.keys(globals).map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const)
  for (const [name, value] of Object.entries(globals))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { PresentationClock } = await import('../src/lib/presentation-clock')
    const { SessionSidebar } = await import('../src/screens/session-sidebar')
    const listeners = new Set<() => void>()
    let now = 0
    const clock = {
      now: () => now,
      subscribe(listener: () => void) {
        listeners.add(listener)
        return () => {
          listeners.delete(listener)
        }
      }
    }
    const projects = [project('Open', 0), project('Folded', 1, true)]
    const sessions = [
      session('b', 'Folded', 100),
      session('top', 'Folded', 10, true),
      session('a', 'Folded', 100),
      session('folder', null, 500),
      session('open', 'Open', 110)
    ]
    const container = window.document.getElementById('root')!
    const root = createRoot(container)
    const menus: string[] = []
    const noOp = () => {}
    const show = (selected?: string) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <PresentationClock.Provider value={clock}>
              <SessionSidebar
                projects={projects}
                sessions={sessions}
                selected={selected}
                onRenameDone={noOp}
                onNew={noOp}
                onSelect={noOp}
                onCommand={async () => true}
                commandId={() => 'test'}
                sessionActions={(session) => {
                  menus.push(session.id)
                  return {
                    onRename: noOp,
                    onTogglePin: noOp,
                    onToggleUnread: noOp,
                    onDelete: noOp
                  }
                }}
              />
            </PresentationClock.Provider>
          </TooltipProvider>
        )
      )
    const rowIds = (root: ParentNode = container) =>
      [...root.querySelectorAll('[data-session-row-id]')].map((node) => node.getAttribute('data-session-row-id'))
    const folded = () => container.querySelector<HTMLElement>('[data-project-id="Folded"]')!
    try {
      await show()
      assert.deepEqual(rowIds(), ['top', 'a', 'b', 'open', 'folder'])
      menus.length = 0
      await React.act(async () => folded().querySelector<HTMLButtonElement>('button[aria-expanded]')!.click())
      assert.deepEqual(rowIds(), ['top', 'open', 'folder'])
      assert.ok(!menus.includes('a') && !menus.includes('b'), 'folding does not prepare the hidden Sessions')
      menus.length = 0
      const openRow = container.querySelector('[data-session-row-id="open"]')!
      assert.ok(openRow.querySelector('[data-slot="provider-mark"][title="Codex"]'))
      assert.doesNotMatch(openRow.textContent!, /example-model/)
      const tick = (time: number) =>
        React.act(async () => {
          now = time
          for (const listener of listeners) listener()
        })
      // A read Done keeps its mark for 30 seconds after it finished; no row shows an age (GEN-290).
      assert.match(openRow.textContent!, /Done/)
      assert.doesNotMatch(openRow.textContent!, /\bnow\b/)
      await tick(29_999)
      assert.match(openRow.textContent!, /Done/)
      await tick(30_000)
      assert.doesNotMatch(openRow.textContent!, /Done/)
      assert.deepEqual(menus, [], 'clock ticks do not prepare Session menus')
      await show('b')
      assert.deepEqual(rowIds(folded()), ['a', 'b'])
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    window.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})
