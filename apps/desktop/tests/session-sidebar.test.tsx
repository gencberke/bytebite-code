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
  latestModelSelection: { provider: 'Codex', model: id, effort: null },
  pendingRequests: 0,
  pendingQuestions: 0
})

test('the clock updates only visible age labels and a selected Session opens its group', async () => {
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
    const mapped: string[] = []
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
                modelLabel={(model) => {
                  mapped.push(model)
                  return model
                }}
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
      mapped.length = 0
      await React.act(async () => folded().querySelector<HTMLButtonElement>('button[aria-expanded]')!.click())
      assert.deepEqual(rowIds(), ['top', 'open', 'folder'])
      assert.ok(!mapped.includes('a') && !mapped.includes('b'), 'folding does not prepare the hidden Sessions')
      mapped.length = 0
      menus.length = 0
      const openRow = container.querySelector('[data-session-row-id="open"]')!
      const tick = (time: number) =>
        React.act(async () => {
          now = time
          for (const listener of listeners) listener()
        })
      await tick(59_999)
      assert.match(openRow.textContent!, /now/)
      await tick(60_000)
      assert.match(openRow.textContent!, /1m/)
      assert.deepEqual(mapped, [], 'clock ticks do not map models for open or folded Sessions')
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
