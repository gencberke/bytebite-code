import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test, { type TestContext } from 'node:test'
import { JSDOM } from 'jsdom'
import type { ProviderEntryInput, ProviderEntryView } from '../src/components/settings/provider-management-view'

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

// GEN-223: adding an account asks for a name, then the provider's own sign-in starts once and
// the dialog follows it until the account is ready. Rendered with the real components.
async function withDom(t: TestContext, run: (window: JSDOM['window']) => Promise<void>) {
  const dom = new JSDOM('<!doctype html><html><body></body></html>', {
    url: 'http://localhost/',
    pretendToBeVisual: true
  })
  const window = dom.window
  const names = [
    'window',
    'document',
    'navigator',
    'Node',
    'Element',
    'HTMLElement',
    'HTMLButtonElement',
    'SVGElement',
    'Document',
    'DocumentFragment',
    'ShadowRoot',
    'MutationObserver',
    'NodeFilter',
    'KeyboardEvent',
    'MouseEvent',
    'PointerEvent',
    'Event',
    'CustomEvent',
    'FocusEvent',
    'DOMRect',
    'getComputedStyle',
    'requestAnimationFrame',
    'cancelAnimationFrame'
  ] as const
  const previous = new Map<string, PropertyDescriptor | undefined>()
  const define = (name: string, value: unknown) => {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  for (const name of names) define(name, (window as unknown as Record<string, unknown>)[name])
  define(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  )
  define('IS_REACT_ACT_ENVIRONMENT', true)
  try {
    await run(window)
  } finally {
    t.mock.timers.reset()
    window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
}

const frame = () => new Promise((resolve) => setTimeout(resolve, 30))
const button = (root: ParentNode, text: string) =>
  [...root.querySelectorAll<HTMLButtonElement>('button')].find((item) => item.textContent?.trim() === text)


/** Types into a controlled input the way React listens for it. */
function type(input: HTMLInputElement | HTMLSelectElement, value: string) {
  const select = input.tagName === 'SELECT'
  const prototype = select ? window.HTMLSelectElement : window.HTMLInputElement
  Object.getOwnPropertyDescriptor(prototype.prototype, 'value')!.set!.call(input, value)
  input.dispatchEvent(new window.Event(select ? 'change' : 'input', { bubbles: true }))
}

test('a name-only Claude account saves without paths and signs in once with its email', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { ProviderManagement } = await import('../src/components/settings/provider-management')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const saved: ProviderEntryInput[] = []
    const signIns: [string, string | undefined][] = []
    const account: ProviderEntryView = {
      id: 'work',
      provider: 'Claude',
      name: 'Work',
      command: 'claude',
      configDirectory: '/data/providers/p1',
      mark: { name: 'Claude', mark: 'claude' },
      profile: { id: 'p1', revision: '1', executablePath: null },
      status: 'signed-out',
      catalog: [],
      catalogStale: false,
      identityLocked: false,
      capabilities: ''
    }
    let setInstances: (instances: ProviderEntryView[]) => void = () => undefined
    function Harness() {
      const [instances, set] = React.useState<ProviderEntryView[]>([])
      setInstances = set
      return (
        <TooltipProvider>
          <ProviderManagement
            namedProfiles
            instances={instances}
            onCheck={() => undefined}
            onSave={async (_, value) => {
              saved.push(value)
              set([account])
              return { profileId: 'p1' }
            }}
            onSignIn={async (id, email) => {
              signIns.push([id, email])
              set([{ ...account, signIn: { running: true, url: null, error: null } }])
              return undefined
            }}
          />
        </TooltipProvider>
      )
    }
    const root = createRoot(document.body.appendChild(document.createElement('div')))
    try {
      await React.act(async () => root.render(<Harness />))
      await React.act(async () => button(document, 'Add account')!.click())
      const dialog = () => document.querySelector('[role="dialog"]')!
      await React.act(async () => {
        type(dialog().querySelector('input[aria-label="Instance name"]')!, 'Work')
        type(dialog().querySelector('select[aria-label="Instance provider"]')!, 'Claude')
      })
      await React.act(async () => type(dialog().querySelector('input[aria-label="Account email"]')!, 'me@example.test'))
      // The paths wait under Advanced and are not required.
      assert.ok(dialog().querySelector('details input[aria-label="Configuration directory"]'))
      await React.act(async () => button(dialog(), 'Continue')!.click())
      await React.act(frame)
      assert.deepEqual(saved, [
        { provider: 'Claude', name: 'Work', command: '', configDirectory: '', email: 'me@example.test' }
      ])
      assert.deepEqual(signIns, [['work', 'me@example.test']])
      assert.match(dialog().textContent!, /Finish signing in to Claude in your browser/)

      await React.act(async () => setInstances([{ ...account, status: 'ready', version: '2.1.311' }]))
      assert.match(dialog().textContent!, /Signed in\. The account is ready\./)
      assert.deepEqual(signIns.length, 1, 'the sign-in starts once')
      assert.ok(button(dialog(), 'Done'))
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('a sign-in whose account check then fails says why and offers the check again', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { ProviderManagement } = await import('../src/components/settings/provider-management')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const checks: string[] = []
    const account: ProviderEntryView = {
      id: 'work',
      provider: 'Claude',
      name: 'Work',
      command: 'claude',
      configDirectory: '/data/providers/p1',
      mark: { name: 'Claude', mark: 'claude' },
      profile: { id: 'p1', revision: '1', executablePath: null },
      status: 'signed-out',
      catalog: [],
      catalogStale: false,
      identityLocked: false,
      capabilities: ''
    }
    let setInstances: (instances: ProviderEntryView[]) => void = () => undefined
    function Harness() {
      const [instances, set] = React.useState<ProviderEntryView[]>([])
      setInstances = set
      return (
        <TooltipProvider>
          <ProviderManagement
            namedProfiles
            instances={instances}
            onCheck={() => undefined}
            onRetryCheck={(id) => checks.push(id)}
            onSave={async () => {
              set([account])
              return { profileId: 'p1' }
            }}
            onSignIn={async () => {
              set([{ ...account, signIn: { running: true, url: null, error: null } }])
              return undefined
            }}
          />
        </TooltipProvider>
      )
    }
    const root = createRoot(document.body.appendChild(document.createElement('div')))
    try {
      await React.act(async () => root.render(<Harness />))
      await React.act(async () => button(document, 'Add account')!.click())
      const dialog = () => document.querySelector('[role="dialog"]')!
      await React.act(async () => {
        type(dialog().querySelector('input[aria-label="Instance name"]')!, 'Work')
        type(dialog().querySelector('select[aria-label="Instance provider"]')!, 'Claude')
      })
      await React.act(async () => button(dialog(), 'Continue')!.click())
      await React.act(frame)
      assert.match(dialog().textContent!, /Finish signing in to Claude in your browser/)

      // The browser sign-in finished; the account's check that follows failed.
      await React.act(async () =>
        setInstances([{ ...account, status: 'failed', reason: 'Claude model missing efforts' }])
      )
      assert.doesNotMatch(dialog().textContent!, /Preparing the account/)
      assert.match(dialog().querySelector('[role="alert"]')!.textContent!, /Claude model missing efforts/)
      await React.act(async () => button(dialog(), 'Check again')!.click())
      assert.deepEqual(checks, ['work'])
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})
