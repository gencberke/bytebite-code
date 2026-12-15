import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { WorkspaceChangesState } from '../src/app-source/workspace-changes-source'
import type { WorkspaceChangesData } from '../src/generated/contracts'

// Radix decides at import whether layout effects run, so the document exists before the panel loads.
const dom = new JSDOM('<div id="root"></div>', { url: 'http://localhost/' })
const window = dom.window
const browser = ['navigator', 'Node', 'Element', 'HTMLElement', 'Event', 'CustomEvent', 'getComputedStyle'] as const
const globals: Record<string, unknown> = {
  ...Object.fromEntries(browser.map((name) => [name, (window as unknown as Record<string, unknown>)[name]])),
  window,
  document: window.document
}
const previous = Object.keys(globals).map((key) => [key, Object.getOwnPropertyDescriptor(globalThis, key)] as const)
for (const [key, value] of Object.entries(globals)) {
  Object.defineProperty(globalThis, key, { configurable: true, writable: true, value })
}
test.after(() => {
  window.close()
  for (const [key, descriptor] of previous) {
    if (descriptor) Object.defineProperty(globalThis, key, descriptor)
    else Reflect.deleteProperty(globalThis, key)
  }
})

// The JSX below compiles to React.createElement.
const React = await import('react')
const { renderToStaticMarkup } = await import('react-dom/server')
const { ChangesPanel } = await import('../src/components/changes-panel/changes-panel')
const { TooltipProvider } = await import('../src/components/ui/tooltip')
const { workspaceChangesView } = await import('../src/screens/workspace-changes-mapping')
const { changesOpenItem } = await import('../src/screens/side-panel-mapping')

const read = (data: WorkspaceChangesData): WorkspaceChangesState => ({
  sessionId: 'session',
  pending: false,
  snapshot: { epoch: 'epoch', sessionId: 'session', workspace: 'C:\\work\\ledger', data }
})

/** The panel as the side panel mounts it, with Retry wired. */
function panel(state: WorkspaceChangesState) {
  const rendered = new JSDOM(
    renderToStaticMarkup(
      <TooltipProvider>
        <ChangesPanel state={workspaceChangesView(state)} onRetry={() => {}} />
      </TooltipProvider>
    )
  )
  const body = rendered.window.document.body
  const result = {
    text: body.textContent ?? '',
    buttons: [...body.querySelectorAll('button')].map((button) => button.textContent),
    failureMarks: body.querySelectorAll('.text-destructive').length
  }
  rendered.window.close()
  return result
}

test('a platform without workspace changes says so plainly, with no failure mark and nothing to retry', () => {
  const message = 'Workspace changes are not available on Windows yet.'
  const state = read({ kind: 'platformUnavailable', message })
  assert.deepEqual(panel(state), { text: message, buttons: [], failureMarks: 0 })
  assert.equal(changesOpenItem(state).summary, 'Changes unavailable')
})

test('an unavailable workspace still reads as a failure that can be retried', () => {
  const message = 'Workspace folder is unavailable.'
  const state = read({ kind: 'unavailable', message })
  assert.deepEqual(panel(state), { text: `${message}Retry`, buttons: ['Retry'], failureMarks: 1 })
  assert.equal(changesOpenItem(state).summary, 'Changes unavailable')
})
