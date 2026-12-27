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

const claude = { id: 'claude', name: 'Claude Code', provider: { name: 'Claude Code', mark: 'claude' as const } }
const target = (harness: typeof provider | typeof claude, add: NativeTarget['add']): NativeTarget => ({
  id: harness.id + '-config',
  source: harness.id + '.config',
  harnesses: [harness],
  add
})
async function renderExtensions(
  window: JSDOM['window'],
  library: () => LocalLibrary,
  run: (React: typeof import('react'), dialog: () => HTMLElement) => Promise<void>,
  sources?: import('../src/components/extensions/extension-view').ExtensionSources
) {
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { Extensions } = await import('../src/components/extensions/extensions')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const back: { current: (() => boolean) | null } = { current: null }
  function Page() {
    const [current, update] = React.useState(library)
    return (
      <TooltipProvider>
        <Extensions
          library={current}
          projects={[]}
          harnesses={[provider, claude]}
          loading={false}
          error={false}
          refresh={() => update(library())}
          onBack={back}
          onClose={() => {}}
          onAsk={() => {}}
          sources={sources}
        />
      </TooltipProvider>
    )
  }
  const root = createRoot(window.document.getElementById('root')!)
  try {
    await React.act(async () => root.render(<Page />))
    await run(React, () => window.document.querySelector<HTMLElement>('[role="dialog"]')!)
  } finally {
    await React.act(async () => root.unmount())
  }
}

test('one add reaches every chosen harness, retries only a failed one and then signs in', async () => {
  await withDom(async (window, flush) => {
    const adds: string[] = []
    const items: InstalledExtension[] = []
    let revision = 1
    let finishSignIn = () => {}
    const library = (): LocalLibrary => {
      const current = revision
      const accepts = (harness: typeof provider | typeof claude): NativeTarget =>
        target(harness, async (server) => {
          assert.ok('url' in server)
          adds.push(`${harness.id}:r${current}:${server.name}:${server.url}`)
          if (harness === claude && current === 1) {
            revision = 2
            throw new Error('The file changed.')
          }
          items.push({
            id: harness.id + '-elevenlabs',
            name: 'ElevenLabs',
            nativeName: 'elevenlabs--bb-0123456789abcdef',
            kind: 'MCP server',
            service: 'ElevenLabs',
            endpoint: 'same',
            target: accepts(harness),
            enabled: true,
            signIn: () => new Promise<void>((resolve) => (finishSignIn = resolve))
          })
        })
      return {
        markets: [],
        items: [...items],
        versions: [],
        targets: [accepts(provider), accepts(claude)],
        partial: false
      }
    }
    await renderExtensions(window, library, async (React, dialog) => {
      const click = async (root: ParentNode, label: string) => {
        const found = button(root, label)
        assert.ok(found, label)
        await React.act(async () => found.click())
        await flush()
      }
      await click(window.document, 'Add')
      await writeInput(window, React, dialog().querySelector('input')!, 'eleven')
      await click(dialog(), 'Set up ElevenLabs')
      await click(dialog(), 'Add to 2 harnesses')
      const url = 'https://api.elevenlabs.io/v1/mcp'
      assert.deepEqual(adds, [`codex:r1:elevenlabs:${url}`, `claude:r1:elevenlabs:${url}`])
      assert.match(dialog().querySelector('[role="alert"]')?.textContent ?? '', /changed/)
      assert.equal(dialog().querySelectorAll('[role="alert"]').length, 1)
      await click(dialog(), 'Change name')
      assert.equal(button(dialog(), 'Codex')!.disabled, true, 'the harness that succeeded stays done')
      assert.equal(dialog().querySelector<HTMLInputElement>('input')?.value, 'elevenlabs')
      await click(dialog(), 'Add to Claude Code')
      assert.deepEqual(adds.slice(2), [`claude:r2:elevenlabs:${url}`])
      assert.equal(dialog().querySelector('[role="alert"]'), null)
      await click(dialog(), 'Sign in to ElevenLabs for Codex')
      assert.ok(button(dialog(), 'Cancel sign-in to ElevenLabs for Codex'))
      await React.act(async () => finishSignIn())
      await flush()
      assert.match(dialog().textContent ?? '', /Signed in/)
      await click(dialog(), 'View details')
      assert.equal([...window.document.querySelectorAll('h1')].at(-1)?.textContent, 'ElevenLabs')
      const switches = window.document.querySelectorAll('[role="switch"][aria-checked="true"]')
      assert.equal(switches.length, 2, 'both declarations belong to one server')
    })
  })
})

test('a pasted link is refused where the native validator refuses it', async () => {
  await withDom(async (window, flush) => {
    const library = (): LocalLibrary => ({
      markets: [],
      items: [],
      versions: [],
      targets: [target(provider, async () => {})],
      partial: false
    })
    await renderExtensions(window, library, async (React, dialog) => {
      await React.act(async () => button(window.document, 'Add')!.click())
      const input = () => dialog().querySelector<HTMLInputElement>('input')!
      for (const url of [
        'http://example.org/mcp',
        'https://user:pass@example.org/mcp',
        'https://example.org/{id}',
        'https://example.org/$TOKEN',
        'https://example.org/?',
        'https://example.org/#',
        'https://example.org/' + '\u00e7'.repeat(1024)
      ]) {
        await writeInput(window, React, input(), url)
        assert.equal(dialog().querySelector('button[aria-label^="Set up"]'), null, url)
      }
      await writeInput(window, React, input(), 'https://mcp.example.org/mcp')
      await React.act(async () => button(dialog(), 'Set up mcp.example.org')!.click())
      await flush()
      assert.equal(input().value, 'example-org')
      assert.equal(button(dialog(), 'Add to Codex')!.disabled, false)
      for (const name of ['bytebite-code', 'CODEX_APPS', 'docs--bb-1']) {
        await writeInput(window, React, input(), name)
        assert.equal(button(dialog(), 'Add to Codex')!.disabled, true, name)
      }
    })
  })
})

test('a harness without an off setting drops its entry, and the last entry needs a confirmation', async () => {
  await withDom(async (window, flush) => {
    const calls: string[] = []
    const origin = (id: string) => ({ declaration: id, sourceRevision: 'r1', server: 'docs' })
    const present = new Set(['claude'])
    const entry = (harness: typeof provider | typeof claude): InstalledExtension => ({
      id: harness.id + '-docs',
      name: 'docs',
      nativeName: 'docs',
      kind: 'MCP server',
      endpoint: 'same',
      target: target(harness, async () => {}),
      origin: origin(harness.id),
      remove: async () => {
        calls.push('remove ' + harness.id)
        present.delete(harness.id)
      },
      ...(harness === provider && { enabled: true, setEnabled: async () => {} })
    })
    const library = (): LocalLibrary => ({
      markets: [],
      items: [provider, claude].filter((harness) => present.has(harness.id)).map(entry),
      versions: [],
      targets: [
        target(provider, async (server) => {
          calls.push('add ' + JSON.stringify(server))
          present.add('codex')
        }),
        target(claude, async () => {})
      ],
      partial: false
    })
    await renderExtensions(window, library, async (React, dialog) => {
      const click = async (label: string) => {
        const found = button(window.document, label)
        assert.ok(found, label)
        await React.act(async () => found.click())
        await flush()
      }
      await React.act(async () =>
        [...window.document.querySelectorAll<HTMLButtonElement>('nav button')]
          .find((candidate) => candidate.textContent?.startsWith('Installed'))!
          .click()
      )
      await click('Configure docs · On in Claude Code')
      await click('Use docs in Claude Code')
      assert.match(dialog().textContent ?? '', /Remove docs\?/)
      assert.deepEqual(calls, [])
      await click('Cancel')
      await click('Use docs in Codex')
      assert.deepEqual(calls, ['add ' + JSON.stringify({ name: 'docs', from: origin('claude') })])
      await click('Use docs in Claude Code')
      assert.equal(dialog(), null)
      assert.equal(calls[1], 'remove claude')
    })
  })
})

test('turning off the only entry that can be copied asks first and removes nothing else', async () => {
  await withDom(async (window, flush) => {
    const removed: string[] = []
    const entry = (harness: typeof provider | typeof claude): InstalledExtension => ({
      id: harness.id + '-docs',
      name: 'docs',
      nativeName: 'docs',
      kind: 'MCP server',
      endpoint: 'same',
      target: target(harness, async () => {}),
      remove: async () => void removed.push(harness.id),
      ...(harness === provider
        ? { enabled: true, setEnabled: async () => {} }
        : { origin: { declaration: 'claude', sourceRevision: 'r1', server: 'docs' } })
    })
    const library = (): LocalLibrary => ({
      markets: [],
      items: [provider, claude].filter((harness) => !removed.includes(harness.id)).map(entry),
      versions: [],
      targets: [target(provider, async () => {}), target(claude, async () => {})],
      partial: false
    })
    await renderExtensions(window, library, async (React, dialog) => {
      const click = async (root: ParentNode, label: string) => {
        const found = button(root, label)
        assert.ok(found, label)
        await React.act(async () => found.click())
        await flush()
      }
      await React.act(async () =>
        [...window.document.querySelectorAll<HTMLButtonElement>('nav button')]
          .find((candidate) => candidate.textContent?.startsWith('Installed'))!
          .click()
      )
      await click(window.document, 'Configure docs · On in Codex and Claude Code')
      await click(window.document, 'Use docs in Claude Code')
      assert.deepEqual(removed, [])
      assert.doesNotMatch(dialog().querySelector('ul')!.textContent!, /Codex/)
      await click(dialog(), 'Remove')
      assert.deepEqual(removed, ['claude'])
      assert.equal(dialog(), null)
      assert.ok(button(window.document, 'Use docs in Codex'))
    })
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
            onAsk={() => {}}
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

test('an agent’s proposal is added only where the user chooses, and declining changes nothing', async () => {
  await withDom(async (window, flush) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { ExtensionProposalCard } = await import('../src/components/extensions/proposal-card')
    const calls: unknown[] = []
    const items: InstalledExtension[] = []
    const harness = (id: 'codex' | 'claude', name: string): NativeTarget => {
      const target: NativeTarget = {
        id,
        source: id + '.json',
        harnesses: [{ id, name, provider: { name, mark: id } }],
        add: async (server, proposal) => {
          calls.push([id, server.name, proposal])
          items.push({
            id: id + ':server',
            name: 'ElevenLabs',
            nativeName: server.name + '--bb-0123456789abcdef',
            kind: 'MCP server',
            service: 'ElevenLabs',
            endpoint: 'same',
            enabled: true,
            target,
            signIn: async () => {}
          })
        }
      }
      return target
    }
    const targets = [harness('codex', 'Codex'), harness('claude', 'Claude Code')]
    const answers: boolean[] = []
    const root = createRoot(window.document.getElementById('root')!)
    const card = (id: string) =>
      root.render(
        <TooltipProvider key={id}>
          <ExtensionProposalCard
            id={id}
            change={{
              kind: 'addServer',
              name: 'elevenlabs',
              url: 'https://api.elevenlabs.io/v1/mcp',
              instances: ['codex']
            }}
            agent="Codex"
            reason="Record the voiceover."
            library={{ items: [...items], targets, markets: [], versions: [], partial: false }}
            projects={[]}
            loading={false}
            error={false}
            refresh={() => card(id)}
            resolve={(accepted) => answers.push(accepted)}
            view={() => {}}
          />
        </TooltipProvider>
      )
    const { body } = window.document
    await React.act(async () => card('first'))
    await flush()
    assert.match(body.textContent!, /Codex wants to add ElevenLabs/)
    const box = (label: string) => body.querySelector(`[role="checkbox"][aria-label="${label}"]`)!
    assert.equal(box('Codex').getAttribute('aria-checked'), 'true')
    assert.equal(box('Claude Code').getAttribute('aria-checked'), 'false')
    await React.act(async () => button(body, 'Not now')!.click())
    assert.deepEqual([answers, calls], [[false], []])

    await React.act(async () => card('second'))
    await React.act(async () => button(body, 'Add')!.click())
    await flush()
    assert.deepEqual(calls, [['codex', 'elevenlabs', 'second']])
    assert.ok(button(body, 'Sign in to ElevenLabs for Codex'))
    assert.deepEqual(answers, [false])
    await React.act(async () => button(body, 'Done')!.click())
    assert.deepEqual(answers, [false, true])
    await React.act(async () => root.unmount())
  })
})

test('a Skill switches by the least change each harness offers', async () => {
  const { skillAccess, skillProducts } = await import('../src/components/extensions/skill-products')
  const harness = (id: 'codex' | 'claude' | 'opencode' | 'antigravity') => ({
    id,
    name: id,
    provider: { name: id, mark: id }
  })
  const [codex, claude, opencode, antigravity] = [
    harness('codex'),
    harness('claude'),
    harness('opencode'),
    harness('antigravity')
  ]
  const calls: unknown[] = []
  const home = (owner: typeof codex, ...others: (typeof codex)[]): NativeTarget => ({
    id: owner.id + '-skills',
    source: owner.id + '/skills',
    harnesses: [owner, ...others],
    owners: [owner.id],
    link: async (from) => void calls.push(['link', owner.id, from.directory])
  })
  const off = new Set<string>()
  const config = (owner: typeof codex): NativeTarget => ({
    id: owner.id + '-config',
    source: owner.id + '.json',
    harnesses: [owner],
    skillRule: {
      byName: owner !== codex,
      setting: ({ name }) => (name === 'review' && off.has(owner.id) ? false : undefined),
      apply: async (_, enabled) => void calls.push(['rule', owner.id, enabled])
    }
  })
  const homes = [
    home(codex),
    home(claude, opencode),
    home(opencode),
    home(antigravity),
    config(codex),
    config(claude),
    config(opencode)
  ]
  const entry = (target: NativeTarget, linked: boolean, excluded: string[] = []): InstalledExtension => ({
    id: target.id,
    name: 'review',
    nativeName: 'review',
    kind: 'Skill',
    target,
    excluded,
    skill: {
      folder: 'one',
      file: 'one-file',
      from: { directory: target.id, name: 'review', revision: '1' },
      unlink: linked ? async () => void calls.push(['unlink', target.id]) : undefined
    },
    assignments: () =>
      target.harnesses
        .filter((p) => p.id !== 'antigravity')
        .map((p) => ({
          target: { id: p.id + '-config', source: p.id + '.json', harnesses: [p] },
          apply: async (enabled) => void calls.push(['rule', p.id, enabled])
        }))
  })
  const shared: NativeTarget = { id: 'shared', source: '.agents/skills', harnesses: [codex, opencode, antigravity] }
  const product = (entries: InstalledExtension[]) => {
    const products = skillProducts(entries)
    assert.equal(products.length, 1)
    return Object.fromEntries(skillAccess(products[0]!, homes).map((row) => [row.harness.id, row]))
  }

  const first = product([entry(shared, false)])
  assert.deepEqual(
    Object.values(first).map((row) => [row.harness.id, row.on, !!row.change]),
    [
      ['antigravity', true, false],
      ['claude', false, true],
      ['codex', true, true],
      ['opencode', true, true]
    ]
  )
  await first.claude!.change!()
  await first.codex!.change!()

  // OpenCode also reads Claude's folder, so showing the Skill there again must leave the link alone.
  const linked = product([entry(homes[1]!, true, ['opencode']), entry(homes[0]!, true)])
  assert.deepEqual([linked.claude!.on, linked.opencode!.on], [true, false])
  await linked.claude!.change!()
  await linked.opencode!.change!()
  await linked.codex!.change!()
  assert.deepEqual(calls, [
    ['link', 'claude', 'shared'],
    ['rule', 'codex', false],
    ['unlink', 'claude-skills'],
    ['rule', 'opencode', null],
    ['rule', 'opencode', null],
    ['unlink', 'codex-skills']
  ])

  // From the library, OpenCode is kept off before the link into Claude's folder exists.
  const library = { id: 'library', source: 'skills', harnesses: [] }
  calls.length = 0
  await product([entry(library, false)]).claude!.change!()
  // Turning Claude Code off again drops the link and the setting it needed.
  await product([entry(library, false), entry(homes[1]!, true, ['opencode'])]).claude!.change!()
  // A setting left over from elsewhere does not block a later choice.
  off.add('opencode')
  await product([entry(library, false)]).opencode!.change!()
  assert.deepEqual(calls, [
    ['rule', 'opencode', false],
    ['link', 'claude', 'library'],
    ['unlink', 'claude-skills'],
    ['rule', 'opencode', null],
    ['rule', 'opencode', null],
    ['link', 'opencode', 'library']
  ])
})

test('public sources are asked only on request, and an added Skill opens turned off', async () => {
  await withDom(async (window, flush) => {
    const asked: string[] = []
    const items: InstalledExtension[] = []
    const library = (): LocalLibrary => ({
      markets: [],
      items: [...items],
      versions: [],
      targets: [
        target(provider, async () => {}),
        {
          ...target(claude, async () => {}),
          add: undefined,
          id: 'claude-skills',
          owners: [claude.id],
          link: async () => {}
        }
      ],
      partial: false
    })
    const sources = {
      searchRegistry: async (query: string) => {
        asked.push('registry:' + query)
        return {
          servers: [
            { name: 'Ledger', publisher: 'ledger.example', description: 'Books', url: 'https://ledger.example/mcp' }
          ],
          unsupported: 2
        }
      },
      findSkills: async (repository: string) => {
        asked.push('github:' + repository)
        return { repository, commit: 'a'.repeat(40), skills: [{ name: 'render', path: 'skills/render' }] }
      },
      addSkill: async (repository: string, commit: string, path: string) => {
        asked.push(['add', repository, commit.length, path].join(':'))
        items.push({
          id: 'library-render',
          name: 'render',
          nativeName: 'render',
          kind: 'Skill',
          target: { id: 'library', source: 'skills', harnesses: [] },
          skill: {
            folder: 'render-folder',
            file: 'render-file',
            from: { directory: 'library', name: 'render', revision: '1' }
          },
          remove: async () => {}
        })
        return 'render-folder'
      },
      addSkillFolder: async () => undefined
    }
    await renderExtensions(
      window,
      library,
      async (React, dialog) => {
        const click = async (root: ParentNode, label: string) => {
          const found = button(root, label)
          assert.ok(found, label)
          await React.act(async () => found.click())
          await flush()
        }
        await click(window.document, 'Add')
        const input = () => dialog().querySelector<HTMLInputElement>('input')!
        await writeInput(window, React, input(), 'ledger')
        assert.deepEqual(asked, [])
        await click(dialog(), 'Search the MCP Registry')
        assert.match(dialog().textContent ?? '', /ledger\.example.*/)
        assert.match(dialog().textContent ?? '', /2 results need a key/)
        await writeInput(window, React, input(), 'hyperframes')
        assert.doesNotMatch(dialog().textContent ?? '', /ledger\.example/)
        await click(dialog(), 'Browse HyperFrames Skills')
        await click(dialog(), 'Find Skills on GitHub')
        await click(dialog(), 'Add render')
        assert.deepEqual(asked, [
          'registry:ledger',
          'github:heygen-com/hyperframes',
          'add:heygen-com/hyperframes:40:skills/render'
        ])
        assert.equal([...window.document.querySelectorAll('h1')].at(-1)?.textContent, 'render')
        assert.equal(button(window.document, 'Use render in Claude Code')?.getAttribute('aria-checked'), 'false')
        assert.ok(button(window.document, 'Remove from library…'))
      },
      sources
    )
  })
})
