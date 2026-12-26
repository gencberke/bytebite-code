import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type {
  InstalledExtension,
  LocalLibrary,
  Marketplace,
  NativeTarget
} from '../src/components/extensions/extension-view'

// Vite serves the extension and provider SVG marks as URLs; the test loader provides a local URL.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg'))
      return { format: 'module', source: `export default ${JSON.stringify(url)}`, shortCircuit: true }
    return nextLoad(url, context)
  }
})

async function withDom(run: (window: JSDOM['window'], flush: () => Promise<void>) => Promise<void>) {
  const dom = new JSDOM('<!doctype html><html><body><div id="root"></div></body></html>', {
    url: 'http://localhost/',
    pretendToBeVisual: true
  })
  const window = dom.window
  Object.defineProperty(window.navigator, 'platform', { value: 'Win32' })
  class ObserverStub {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  window.HTMLElement.prototype.scrollTo = function () {}
  window.HTMLElement.prototype.scrollIntoView = function () {}
  window.HTMLElement.prototype.hasPointerCapture = () => false
  window.HTMLElement.prototype.releasePointerCapture = () => {}
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {}
  })) as unknown as typeof window.matchMedia
  window.document.documentElement.dataset.motion = 'reduced'
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['Node', window.Node],
    ['Element', window.Element],
    ['HTMLElement', window.HTMLElement],
    ['HTMLFormElement', window.HTMLFormElement],
    ['HTMLButtonElement', window.HTMLButtonElement],
    ['HTMLInputElement', window.HTMLInputElement],
    ['HTMLTextAreaElement', window.HTMLTextAreaElement],
    ['SVGElement', window.SVGElement],
    ['Document', window.Document],
    ['DocumentFragment', window.DocumentFragment],
    ['ShadowRoot', window.ShadowRoot],
    ['MutationObserver', window.MutationObserver],
    ['NodeFilter', window.NodeFilter],
    ['KeyboardEvent', window.KeyboardEvent],
    ['MouseEvent', window.MouseEvent],
    ['PointerEvent', window.MouseEvent],
    ['Event', window.Event],
    ['CustomEvent', window.CustomEvent],
    ['FocusEvent', window.FocusEvent],
    ['DOMRect', window.DOMRect],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['requestAnimationFrame', window.requestAnimationFrame.bind(window)],
    ['cancelAnimationFrame', window.cancelAnimationFrame.bind(window)],
    ['ResizeObserver', ObserverStub],
    [
      'CSS',
      {
        escape: (value: string) => value.replace(/[^\w-]/g, (char) => `\\${char}`)
      }
    ],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const React = await import('react')
  const flush = async () => {
    for (let round = 0; round < 12; round++) await React.act(() => setImmediate())
  }
  try {
    await run(window, flush)
  } finally {
    window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
}

function button(root: ParentNode, label: string) {
  return [...root.querySelectorAll<HTMLButtonElement>('button')].find(
    (candidate) => candidate.textContent?.trim() === label || candidate.getAttribute('aria-label') === label
  )
}

async function writeInput(
  window: JSDOM['window'],
  React: typeof import('react'),
  input: HTMLInputElement,
  value: string
) {
  const setValue = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!
  await React.act(async () => {
    setValue.call(input, value)
    input.dispatchEvent(new window.Event('input', { bubbles: true }))
  })
}

const provider = {
  id: 'codex',
  name: 'Codex',
  provider: { name: 'Codex', mark: 'codex' as const }
}

test('PluginMarketplace refreshes with the current profile binding after a stale action', async () => {
  await withDom(async (window, flush) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { PluginMarketplace } = await import('../src/components/extensions/plugin-marketplace')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const calls: string[] = []
    const market = (binding: 'B1' | 'B2'): Marketplace => ({
      id: 'claude',
      name: 'Claude Code',
      provider: { name: 'Claude Code', mark: 'claude' },
      packages: false,
      list: async () => {
        calls.push('list ' + binding)
        return binding === 'B1'
          ? [
              {
                selector: 'lint@team',
                origin: 'github.com/acme/lint',
                version: '1.0.0',
                installed: false,
                actions: [
                  {
                    label: 'Install',
                    run: async () => {
                      calls.push('install B1')
                      throw new Error('The plugin or profile changed. Refresh and review it again.')
                    }
                  }
                ]
              }
            ]
          : [
              {
                selector: 'fresh@team',
                origin: 'github.com/acme/fresh',
                version: '2.0.0',
                installed: false,
                actions: [{ label: 'Install', run: async () => {} }]
              }
            ]
      }
    })
    function Harness() {
      const [binding, setBinding] = React.useState<'B1' | 'B2'>('B1')
      return (
        <PluginMarketplace
          markets={[market(binding)]}
          installed={false}
          close={() => {}}
          refresh={() => setBinding('B2')}
        />
      )
    }
    const root = createRoot(window.document.getElementById('root')!)
    try {
      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <Harness />
          </TooltipProvider>
        )
      )
      await React.act(async () =>
        window.document.querySelector<HTMLButtonElement>('button[aria-label="Browse plugins for Claude Code"]')!.click()
      )
      await flush()
      await React.act(async () =>
        window.document.querySelector<HTMLButtonElement>('button[aria-label="Install lint@team"]')!.click()
      )
      const confirm = button(window.document, 'Confirm install')
      assert.ok(confirm)
      await React.act(async () => confirm.click())
      await flush()
      assert.deepEqual(calls, ['list B1', 'install B1'])
      assert.match(window.document.querySelector('[role="alert"]')?.textContent ?? '', /changed/)
      const refresh = button(window.document, 'Refresh plugins')
      assert.ok(refresh, 'the empty listing offers Refresh plugins')
      await React.act(async () => refresh.click())
      await flush()
      assert.deepEqual(calls, ['list B1', 'install B1', 'list B2'])
      assert.ok(window.document.querySelector('button[aria-label="Install fresh@team"]'))
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('direct marketplace input rejects selectors the engine refuses', async () => {
  await withDom(async (window, flush) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { PluginMarketplace } = await import('../src/components/extensions/plugin-marketplace')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const exercise = async (name: string, packages: boolean, example: string, invalid: string, valid: string) => {
      const host = window.document.createElement('div')
      window.document.body.appendChild(host)
      const marketplace: Marketplace = {
        id: name,
        name,
        provider: { name },
        packages,
        direct: { example, install: async () => {} },
        list: async () => []
      }
      const root = createRoot(host)
      try {
        await React.act(async () =>
          root.render(
            <TooltipProvider>
              <PluginMarketplace markets={[marketplace]} installed={false} close={() => {}} refresh={() => {}} />
            </TooltipProvider>
          )
        )
        await React.act(async () =>
          window.document.querySelector<HTMLButtonElement>(`button[aria-label="Browse plugins for ${name}"]`)!.click()
        )
        await flush()
        const input = window.document.querySelector<HTMLInputElement>('input[aria-label="Search plugins"]')!
        await writeInput(window, React, input, invalid)
        assert.equal(button(window.document, 'Review install'), undefined, `${name} refuses ${invalid}`)
        await writeInput(window, React, input, valid)
        assert.ok(button(window.document, 'Review install'), `${name} accepts ${valid}`)
      } finally {
        await React.act(async () => root.unmount())
        host.remove()
      }
    }
    await exercise(
      'Antigravity',
      false,
      'firebase@antigravity-plugins-official',
      'firebase@antigravity-plugins-OFFICIAL',
      'firebase@antigravity-plugins-official'
    )
    await exercise('OpenCode', true, 'package-name@1.2.3', 'pkg@1.0.0+build_meta', '@scope/pkg@1.0.0+build.1')
  })
})

test('a failed native server add refreshes the target and preserves the server form', async () => {
  await withDom(async (window, flush) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { Extensions } = await import('../src/components/extensions/extensions')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const adds: string[] = []
    let refreshed = 0
    const makeLibrary = (revision: 'r1' | 'r2'): LocalLibrary => {
      const target: NativeTarget = {
        id: 'profile-config',
        source: 'config.toml',
        harnesses: [provider],
        add: async (name, url) => {
          adds.push(`${revision}:${name}:${url}`)
          if (revision === 'r1')
            throw new Error('The file, project or profile changed. Refresh Extensions and review the new settings.')
        }
      }
      return { markets: [], items: [], versions: [], targets: [target], partial: false }
    }
    const back: { current: (() => boolean) | null } = { current: null }
    function Harness() {
      const [library, setLibrary] = React.useState(() => makeLibrary('r1'))
      return (
        <TooltipProvider>
          <Extensions
            library={library}
            projects={[]}
            harnesses={[provider]}
            loading={false}
            error={false}
            refresh={() => {
              refreshed++
              setLibrary(makeLibrary('r2'))
            }}
            onBack={back}
            onClose={() => {}}
          />
        </TooltipProvider>
      )
    }
    const root = createRoot(window.document.getElementById('root')!)
    const dialog = () => window.document.querySelector<HTMLElement>('[role="dialog"]')!
    try {
      await React.act(async () => root.render(<Harness />))
      await React.act(async () => button(window.document, 'Add MCP server')!.click())
      const fields = () => [...dialog().querySelectorAll<HTMLInputElement>('input')]
      await writeInput(window, React, fields()[0]!, 'docs')
      await React.act(async () =>
        dialog()
          .querySelector<HTMLButtonElement>('button[aria-label="Configuration target"]')!
          .dispatchEvent(new window.MouseEvent('pointerdown', { bubbles: true, cancelable: true, button: 0 }))
      )
      await flush()
      const option = window.document.querySelector<HTMLElement>('[role="menuitemradio"]')
      assert.ok(option)
      await React.act(async () => option.click())
      await flush()
      assert.ok(dialog().querySelector('button[aria-label="Configuration target: Profile defaults · Codex"]'))
      assert.match(dialog().textContent ?? '', /Existing files keep their Windows access permissions/)
      await writeInput(window, React, fields()[1]!, 'https://example.org/mcp')
      assert.equal(button(dialog(), 'Add disabled')!.disabled, false)
      await React.act(async () => button(dialog(), 'Add disabled')!.click())
      await flush()
      assert.deepEqual(adds, ['r1:docs:https://example.org/mcp'])
      assert.equal(refreshed, 1)
      assert.match(dialog().querySelector('[role="alert"]')?.textContent ?? '', /changed/)
      assert.deepEqual(
        fields().map((input) => input.value),
        ['docs', 'https://example.org/mcp']
      )
      assert.ok(dialog().querySelector('button[aria-label="Configuration target: Profile defaults · Codex"]'))
      await React.act(async () => button(dialog(), 'Add disabled')!.click())
      await flush()
      assert.deepEqual(adds, ['r1:docs:https://example.org/mcp', 'r2:docs:https://example.org/mcp'])
      assert.equal(window.document.querySelector('[role="dialog"]'), null)
      assert.match(
        window.document.querySelector('[data-slot="extensions"]')?.textContent ?? '',
        /added with access off/
      )
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('the server form rejects URL characters the native validator refuses', async () => {
  await withDom(async (window, flush) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { Extensions } = await import('../src/components/extensions/extensions')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const target: NativeTarget = {
      id: 'profile-config',
      source: 'config.toml',
      harnesses: [provider],
      add: async () => {}
    }
    const back: { current: (() => boolean) | null } = { current: null }
    const root = createRoot(window.document.getElementById('root')!)
    const dialog = () => window.document.querySelector<HTMLElement>('[role="dialog"]')!
    try {
      await React.act(async () =>
        root.render(
          <TooltipProvider>
            <Extensions
              library={{ markets: [], items: [], versions: [], targets: [target], partial: false }}
              projects={[]}
              harnesses={[provider]}
              loading={false}
              error={false}
              refresh={() => {}}
              onBack={back}
              onClose={() => {}}
            />
          </TooltipProvider>
        )
      )
      await React.act(async () => button(window.document, 'Add MCP server')!.click())
      const fields = () => [...dialog().querySelectorAll<HTMLInputElement>('input')]
      await writeInput(window, React, fields()[0]!, 'docs')
      await React.act(async () =>
        dialog()
          .querySelector<HTMLButtonElement>('button[aria-label="Configuration target"]')!
          .dispatchEvent(new window.MouseEvent('pointerdown', { bubbles: true, cancelable: true, button: 0 }))
      )
      await flush()
      const option = window.document.querySelector<HTMLElement>('[role="menuitemradio"]')
      assert.ok(option)
      await React.act(async () => option.click())
      await flush()
      for (const url of [
        'https://example.org/{id}',
        'https://example.org/$TOKEN',
        'https://example.org/?',
        'https://example.org/#',
        'https://example.org/' + '\u00e7'.repeat(1024)
      ]) {
        await writeInput(window, React, fields()[1]!, url)
        assert.equal(button(dialog(), 'Add disabled')!.disabled, true, url)
      }
      await writeInput(window, React, fields()[1]!, 'https://example.org/mcp')
      assert.equal(button(dialog(), 'Add disabled')!.disabled, false)
      for (const name of ['bytebite-code', 'CODEX_APPS', 'docs--bb-1']) {
        await writeInput(window, React, fields()[0]!, name)
        assert.equal(button(dialog(), 'Add disabled')!.disabled, true, name)
      }
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('a failed native item edit keeps the dialog and retries with the fresh revision', async () => {
  await withDom(async (window, flush) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { Extensions } = await import('../src/components/extensions/extensions')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const calls: string[] = []
    let committed = false
    const makeLibrary = (revision: 'r1' | 'r2'): LocalLibrary => {
      const target: NativeTarget = {
        id: 'profile-config',
        source: 'config.toml',
        harnesses: [provider]
      }
      const item: InstalledExtension = {
        id: 'profile-config:plugin:test@local',
        nativeName: 'test@local',
        name: 'test@local',
        kind: 'Plugin',
        target,
        enabled: revision === 'r2' && committed,
        setEnabled: async (enabled) => {
          calls.push(`${revision}:${enabled}`)
          if (revision === 'r1')
            throw new Error('The file, project or profile changed. Refresh Extensions and review the new settings.')
          committed = true
        }
      }
      return { markets: [], items: [item], versions: [], targets: [], partial: false }
    }
    const back: { current: (() => boolean) | null } = { current: null }
    function Harness() {
      const [library, setLibrary] = React.useState(() => makeLibrary('r1'))
      return (
        <TooltipProvider>
          <Extensions
            opening={{ project: '', harness: '', kind: '', query: '' }}
            library={library}
            projects={[]}
            harnesses={[provider]}
            loading={false}
            error={false}
            refresh={() => setLibrary(makeLibrary('r2'))}
            onBack={back}
            onClose={() => {}}
          />
        </TooltipProvider>
      )
    }
    const root = createRoot(window.document.getElementById('root')!)
    try {
      await React.act(async () => root.render(<Harness />))
      const row = window.document.querySelector<HTMLButtonElement>('button[aria-label^="Configure test@local"]')
      assert.ok(row)
      await React.act(async () => row.click())
      const toggle = window.document.querySelector<HTMLButtonElement>('button[aria-label="Enable test@local"]')
      assert.ok(toggle)
      await React.act(async () => toggle.click())
      assert.ok(button(window.document, 'Apply change'))
      await React.act(async () => button(window.document, 'Apply change')!.click())
      await flush()
      assert.deepEqual(calls, ['r1:true'])
      assert.match(window.document.querySelector('[role="dialog"]')?.textContent ?? '', /changed/)
      assert.ok(button(window.document, 'Apply change'))
      await React.act(async () => button(window.document, 'Apply change')!.click())
      await flush()
      assert.deepEqual(calls, ['r1:true', 'r2:true'])
      assert.equal(window.document.querySelector('[role="dialog"]'), null)
      assert.match(window.document.querySelector('[data-slot="extensions"]')?.textContent ?? '', /is on/)
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})

test('leaving the marketplace stops the pending catalog read', async () => {
  await withDom(async (window) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { PluginMarketplace } = await import('../src/components/extensions/plugin-marketplace')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const root = createRoot(window.document.getElementById('root')!)
    let stopped = false
    const market: Marketplace = {
      ...provider,
      packages: false,
      list: (signal) =>
        new Promise((resolve) => {
          signal?.addEventListener(
            'abort',
            () => {
              stopped = true
              resolve([])
            },
            { once: true }
          )
        })
    }
    function Harness() {
      const [open, setOpen] = React.useState(true)
      return (
        <TooltipProvider>
          {open && (
            <PluginMarketplace markets={[market]} installed={false} refresh={() => {}} close={() => setOpen(false)} />
          )}
        </TooltipProvider>
      )
    }
    try {
      await React.act(async () => root.render(<Harness />))
      await React.act(async () => button(window.document, 'Browse plugins for Codex')!.click())
      assert.equal(stopped, false)
      await React.act(async () => {
        window.document.dispatchEvent(
          new window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
        )
      })
      assert.equal(window.document.querySelector('[role="dialog"]'), null)
      assert.equal(stopped, true)
    } finally {
      await React.act(async () => root.unmount())
    }
  })
})
