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

const builtIn: ProviderEntryView = {
  id: 'claude',
  provider: 'Claude',
  name: 'Default',
  command: 'claude',
  configDirectory: '',
  mark: { name: 'Claude', mark: 'claude' },
  status: 'ready',
  catalog: [],
  catalogStale: false,
  identityLocked: false
}
/** A provider's row in the Add a provider list. */
const choice = (root: ParentNode, name: string) =>
  [...root.querySelectorAll<HTMLButtonElement>('ul button')].find((item) => item.textContent?.includes(name))!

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

test('signed-out Antigravity offers a recheck and terminal guidance without an in-app login', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { ProviderManagement } = await import('../src/components/settings/provider-management')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const root = createRoot(document.body.appendChild(document.createElement('div')))
    const checks: string[] = []
    const instance: ProviderEntryView = {
      ...builtIn,
      id: 'agy',
      command: 'agy',
      provider: 'Antigravity',
      mark: { name: 'Antigravity', mark: 'antigravity' },
      status: 'signed-out',
      reason: 'Sign in to Antigravity in a terminal.'
    }
    try {
      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <ProviderManagement
              instances={[instance]}
              onCheck={() => undefined}
              onRetryCheck={(id) => checks.push(id)}
              onSignIn={async () => assert.fail('No browser login')}
            />
          </TooltipProvider>
        )
      )
      assert.equal(button(document, 'Sign in'), undefined)
      assert.match(document.body.textContent!, /Sign in to Antigravity in a terminal/)
      await React.act(async () => button(document, 'Check again')!.click())
      assert.deepEqual(checks, ['agy'])
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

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
      identityLocked: false
    }
    let setInstances: (instances: ProviderEntryView[]) => void = () => undefined
    function Harness() {
      const [instances, set] = React.useState<ProviderEntryView[]>([builtIn])
      setInstances = set
      return (
        <TooltipProvider>
          <ProviderManagement
            instances={instances}
            onRestore={async () => undefined}
            onCheck={() => undefined}
            onSave={async (_, value) => {
              saved.push(value)
              set([builtIn, account])
              return { profileId: 'p1' }
            }}
            onSignIn={async (id, email) => {
              signIns.push([id, email])
              set([builtIn, { ...account, signIn: { running: true, url: null, error: null } }])
              return undefined
            }}
          />
        </TooltipProvider>
      )
    }
    const root = createRoot(document.body.appendChild(document.createElement('div')))
    try {
      await React.act(async () => root.render(<Harness />))
      await React.act(async () => button(document, 'Add provider')!.click())
      const dialog = () => document.querySelector('[role="dialog"]')!
      await React.act(async () => choice(dialog(), 'Claude Code').click())
      await React.act(async () => type(dialog().querySelector('input[aria-label="Account name"]')!, 'Work'))
      await React.act(async () => type(dialog().querySelector('input[aria-label="Account email"]')!, 'me@example.test'))
      // The paths wait under Advanced and are not required.
      assert.ok(dialog().querySelector('details input[aria-label="Configuration directory"]'))
      await React.act(async () => button(dialog(), 'Continue')!.click())
      await React.act(frame)
      assert.deepEqual(saved, [
        { provider: 'Claude', name: 'Work', command: '', configDirectory: '', email: 'me@example.test' }
      ])
      assert.deepEqual(signIns, [['work', 'me@example.test']])
      assert.match(dialog().textContent!, /Finish signing in to Claude Code in your browser/)

      await React.act(async () => setInstances([builtIn, { ...account, status: 'ready', version: '2.1.311' }]))
      assert.match(dialog().textContent!, /Claude Code is ready/)
      assert.deepEqual(signIns.length, 1, 'the sign-in starts once')
      assert.ok(button(dialog(), 'Done'))
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('Add provider brings a removed one back and follows it from missing to ready; Remove says what it costs (GEN-352)', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { ProviderManagement } = await import('../src/components/settings/provider-management')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const calls: string[] = []
    let answer: string | undefined = 'Wait for the provider update to finish before adding this provider.'
    let setInstances: (instances: ProviderEntryView[]) => void = () => undefined
    function Harness() {
      const [instances, set] = React.useState<ProviderEntryView[]>([])
      setInstances = set
      return (
        <TooltipProvider>
          <ProviderManagement
            instances={instances}
            removed={instances.length ? [] : [{ id: 'claude', provider: 'Claude', mark: builtIn.mark }]}
            onCheck={(id) => calls.push(`check ${id}`)}
            onRestore={async (id) => {
              calls.push(`restore ${id}`)
              if (!answer) set([{ ...builtIn, status: 'missing' }])
              return answer
            }}
            onRemove={async (instance) => {
              calls.push(`remove ${instance.id}`)
              set([])
              return undefined
            }}
            onSave={async () => ({})}
            onSignIn={async (id) => void calls.push(`sign in ${id}`)}
            onUpdate={(id) => calls.push(`update ${id}`)}
          />
        </TooltipProvider>
      )
    }
    const root = createRoot(document.body.appendChild(document.createElement('div')))
    const dialog = () => document.querySelector('[role="dialog"]')!
    try {
      await React.act(async () => root.render(<Harness />))
      await React.act(async () => button(document, 'Add provider')!.click())
      await React.act(async () => choice(dialog(), 'Claude Code').click())
      assert.match(dialog().querySelector('[role="alert"]')!.textContent!, /provider update to finish/)
      answer = undefined
      await React.act(async () => choice(dialog(), 'Claude Code').click())
      assert.match(dialog().textContent!, /Not installed/)
      assert.match(dialog().textContent!, /npm install -g @anthropic-ai\/claude-code/)
      await React.act(async () => button(dialog(), 'Check again')!.click())
      // A CLI too broken to use offers its update, and a refused account a new sign-in: neither is a dead end.
      await React.act(async () =>
        setInstances([{ ...builtIn, status: 'incompatible', update: { state: 'available', latestVersion: '9.9.9' } }])
      )
      await React.act(async () => button(dialog(), 'Update to 9.9.9')!.click())
      assert.equal(calls.pop(), 'update claude')
      await React.act(async () => setInstances([{ ...builtIn, status: 'failed', authenticationRejected: true }]))
      assert.ok(button(dialog(), 'Sign in'))
      // Only the user starts a sign-in for a provider that was already theirs.
      await React.act(async () => setInstances([{ ...builtIn, status: 'signed-out' }]))
      await React.act(frame)
      assert.deepEqual(calls, ['restore claude', 'restore claude', 'check claude'])
      await React.act(async () => button(dialog(), 'Sign in')!.click())
      await React.act(async () => setInstances([{ ...builtIn, sessionCount: 2 }]))
      await React.act(async () => button(dialog(), 'Done')!.click())
      await React.act(frame)

      const actions = document.querySelector<HTMLButtonElement>('button[aria-label="Actions for Claude Code"]')!
      await React.act(async () =>
        actions.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
      )
      const item = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(
        (entry) => entry.textContent === 'Remove…'
      )!
      await React.act(async () => item.click())
      await React.act(frame)
      assert.match(dialog().textContent!, /2 sessions use it.*can continue once you add it back/)
      await React.act(async () => button(dialog(), 'Remove')!.click())
      await React.act(frame)
      assert.deepEqual(calls.slice(3), ['sign in claude', 'remove claude'])
      assert.equal(document.activeElement, button(document, 'Add provider'), 'focus lands where it can be undone')
      assert.match(document.body.textContent!, /No providers in your list/)
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('an account with a missing executable path offers a correction instead of a global install', async (t) => {
  await withDom(t, async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { AddProviderDialog } = await import('../src/components/settings/add-provider-dialog')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const command = 'C:\\Tools\\claude.exe'
    const account: ProviderEntryView = {
      ...builtIn,
      id: 'work',
      command,
      profile: { id: 'p1', revision: '1', executablePath: command },
      status: 'missing'
    }
    const root = createRoot(document.body.appendChild(document.createElement('div')))
    const checks: string[] = []
    try {
      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <AddProviderDialog
              initialStep={{ kind: 'setup', find: (instance) => instance.id === account.id }}
              instances={[account]}
              removed={[]}
              onRestore={async () => undefined}
              onSave={async () => ({})}
              onCheck={(id) => checks.push(id)}
              onClose={() => undefined}
            />
          </TooltipProvider>
        )
      )
      const dialog = document.querySelector('[role="dialog"]')!
      assert.match(dialog.textContent!, /correct or clear the executable path/)
      assert.doesNotMatch(dialog.textContent!, /npm install|Install guide|Not installed/)
      await React.act(async () => button(dialog, 'Check again')!.click())
      assert.deepEqual(checks, ['work'])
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
      identityLocked: false
    }
    let setInstances: (instances: ProviderEntryView[]) => void = () => undefined
    function Harness() {
      const [instances, set] = React.useState<ProviderEntryView[]>([builtIn])
      setInstances = set
      return (
        <TooltipProvider>
          <ProviderManagement
            instances={instances}
            onRestore={async () => undefined}
            onCheck={() => undefined}
            onRetryCheck={(id) => checks.push(id)}
            onSave={async () => {
              set([builtIn, account])
              return { profileId: 'p1' }
            }}
            onSignIn={async () => {
              set([builtIn, { ...account, signIn: { running: true, url: null, error: null } }])
              return undefined
            }}
          />
        </TooltipProvider>
      )
    }
    const root = createRoot(document.body.appendChild(document.createElement('div')))
    try {
      await React.act(async () => root.render(<Harness />))
      await React.act(async () => button(document, 'Add provider')!.click())
      const dialog = () => document.querySelector('[role="dialog"]')!
      await React.act(async () => choice(dialog(), 'Claude Code').click())
      await React.act(async () => type(dialog().querySelector('input[aria-label="Account name"]')!, 'Work'))
      await React.act(async () => button(dialog(), 'Continue')!.click())
      await React.act(frame)
      assert.match(dialog().textContent!, /Finish signing in to Claude Code in your browser/)

      // The browser sign-in finished; the account's check that follows failed.
      await React.act(async () =>
        setInstances([builtIn, { ...account, status: 'failed', reason: 'Claude model missing efforts' }])
      )
      assert.doesNotMatch(dialog().textContent!, /Looking for it/)
      assert.match(dialog().querySelector('[role="alert"]')!.textContent!, /Claude model missing efforts/)
      await React.act(async () => button(dialog(), 'Check again')!.click())
      assert.deepEqual(checks, ['work'])
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})
