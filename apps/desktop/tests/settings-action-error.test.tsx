import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type { SettingsPageId } from '../src/components/settings/settings-view'
import type { Command, Snapshot } from '../src/generated/contracts'

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type Engine = {
  decide: (command: Command) => string | undefined
  handlers: Map<string, () => unknown>
  snapshot: Snapshot
}
type Harness = {
  ScriptedEngine: new () => Engine
  gate(): { promise: Promise<void>; release(): void }
  openRealController(engine: Engine): Promise<{
    controller: SessionController
    source: { settingsStore: { load(): Promise<unknown> } }
    close(): void
  }>
}
const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

async function withSettings(
  page: SettingsPageId,
  setup: (engine: Engine, gate: Harness['gate']) => void,
  verify: (screen: {
    container: HTMLElement
    controller: SessionController
    click(button: HTMLElement): Promise<void>
    closed(): boolean
    flush(): Promise<void>
  }) => Promise<void>,
  loadOnStartup = false
) {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  window.HTMLElement.prototype.scrollTo = function () {}
  window.HTMLElement.prototype.scrollIntoView = function () {}
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {}
  })) as unknown as typeof window.matchMedia
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['HTMLButtonElement', window.HTMLButtonElement],
    ['HTMLFormElement', window.HTMLFormElement],
    ['HTMLInputElement', window.HTMLInputElement],
    ['SVGElement', window.SVGElement],
    ['Document', window.Document],
    ['DocumentFragment', window.DocumentFragment],
    ['ShadowRoot', window.ShadowRoot],
    ['NodeFilter', window.NodeFilter],
    ['CustomEvent', window.CustomEvent],
    ['Element', window.Element],
    ['Node', window.Node],
    ['Event', window.Event],
    ['MouseEvent', window.MouseEvent],
    ['PointerEvent', window.MouseEvent],
    ['KeyboardEvent', window.KeyboardEvent],
    ['FocusEvent', window.FocusEvent],
    ['DOMRect', window.DOMRect],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['requestAnimationFrame', window.requestAnimationFrame.bind(window)],
    ['cancelAnimationFrame', window.cancelAnimationFrame.bind(window)],
    [
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    ],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SettingsScreen } = await import('../src/screens/settings-screen')
  const { ProviderUpdateRequests } = await import('../src/app/provider-update-requests')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')

  const { ScriptedEngine, openRealController, gate } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine()
  setup(engine, gate)
  const app = await openRealController(engine)
  const { controller } = app
  const updateRequests = new ProviderUpdateRequests(controller.action, controller.commandId, () =>
    controller.source.providers?.read()
  )
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const flush = async () => {
    for (let round = 0; round < 20; round++) await React.act(() => setImmediate())
  }
  try {
    if (loadOnStartup) await app.source.settingsStore.load()
    let closed = false
    const renderPage = (current: SettingsPageId) =>
      root.render(
        <TooltipProvider>
          <SettingsScreen
            controller={controller}
            page={current}
            onPageChange={renderPage}
            onClose={() => {
              closed = true
            }}
            updateRequests={updateRequests}
          />
        </TooltipProvider>
      )
    await React.act(async () => renderPage(page))
    await flush()
    // Settings opens as a dialog over the app (D-59), so its content is portalled to the body.
    await verify({
      container: window.document.body,
      controller,
      closed: () => closed,
      click: async (button) => React.act(async () => button.click()),
      flush
    })
  } finally {
    await React.act(async () => root.unmount())
    app.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
}

test('the open Settings screen shows a refusal when it arrives', async () => {
  await withSettings(
    'providers',
    (engine) => {
      engine.decide = (command) =>
        command.kind === 'setProviderUpdateChecks' ? 'Update checks could not be changed.' : undefined
    },
    async ({ container, controller, click, flush }) => {
      assert.doesNotMatch(container.textContent ?? '', /Could not complete the action/)
      const toggle = container.querySelector<HTMLButtonElement>('[aria-label="Check for provider updates"]')
      assert.ok(toggle, 'the update-checks switch is shown')
      await click(toggle)
      await flush()
      assert.equal(controller.actionError, 'Update checks could not be changed.', 'the refusal reached the controller')
      assert.match(container.textContent ?? '', /Could not complete the action/)
      assert.match(container.textContent ?? '', /Update checks could not be changed\./)
      const dismiss = [...container.querySelectorAll('button')].find((button) => button.textContent === 'Dismiss')
      assert.ok(dismiss)
      await click(dismiss)
      assert.equal(controller.actionError, undefined)
      assert.doesNotMatch(container.textContent ?? '', /Could not complete the action/)
    }
  )
})

test('Providers names the eligible CLI and sends one Update all request alongside a manual install', async () => {
  const targets: (string | null)[] = []
  await withSettings(
    'providers',
    (engine) => {
      const codex = engine.snapshot.providerChecks[0]!
      engine.snapshot.providerChecks.push({ ...codex, provider: 'Claude', providerInstance: 'claude' })
      engine.snapshot.providerUpdates = {
        checksEnabled: true,
        manualCommands: [],
        entries: [
          { providerInstance: 'default', state: 'available', currentVersion: '0.172.0', latestVersion: '0.177.3' },
          {
            providerInstance: 'claude',
            state: 'available',
            currentVersion: '2.1.311',
            latestVersion: '2.1.320',
            manualCommand: 'brew upgrade --cask claude-code'
          }
        ]
      }
      engine.decide = (command) => {
        if (command.kind === 'updateProviders') targets.push(command.providerInstance)
        return undefined
      }
    },
    async ({ container, click, flush }) => {
      const summary = container.querySelector('[data-slot="provider-update-all"]')
      assert.match(summary?.textContent ?? '', /Codex/)
      assert.doesNotMatch(summary?.textContent ?? '', /Claude/)
      assert.match(container.textContent ?? '', /brew upgrade --cask claude-code/)
      const update = summary?.querySelector('button')
      assert.ok(update)
      assert.equal(update.textContent?.trim(), 'Update all')
      await click(update)
      await flush()
      assert.deepEqual(targets, [null])
    }
  )
})

test('the first subscription reconciles an appearance save made after the startup read', async () => {
  let connect!: () => void
  let persisted = { mode: 'dark' }
  await withSettings(
    'appearance',
    (engine, gate) => {
      const subscription = gate()
      connect = subscription.release
      // Neither the first snapshot nor the subscription exists on the host until this opens.
      engine.handlers.set('connect', async () => {
        await subscription.promise
        return engine.snapshot
      })
      engine.handlers.set('read_settings', () => ({
        sequence: engine.snapshot.sequence,
        settings: [{ key: 'appearance', value: persisted }]
      }))
      engine.decide = (command) => {
        if (command.kind !== 'saveSetting') return
        if (command.setting.value && typeof command.setting.value === 'object' && 'mode' in command.setting.value) {
          if (command.setting.value.mode === 'light') {
            persisted = { mode: 'light' }
            engine.snapshot = { ...engine.snapshot, sequence: engine.snapshot.sequence + 1 }
            return
          }
        }
        return 'Appearance could not be changed.'
      }
    },
    async ({ container, controller, click, flush }) => {
      const theme = () => container.querySelector<HTMLButtonElement>('button[aria-label^="Mode, "]')!
      const choose = async (label: string) => {
        const { act } = await import('react')
        await act(async () => {
          theme().dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
        })
        const item = [...container.querySelectorAll<HTMLElement>('[role="menuitemradio"]')].find(
          (item) => item.textContent === label
        )
        assert.ok(item, label)
        await click(item)
      }
      try {
        assert.equal(theme().textContent, 'Dark', 'the startup read sets the initial theme')
        assert.equal(Boolean(controller.read().snapshot), false, 'the first subscription is still pending')
        await choose('Light')
        await flush()
        assert.equal(persisted.mode, 'light', 'the host accepted the new theme before subscribing')
        connect()
        await flush()
        assert.equal(Boolean(controller.read().snapshot), true)
        await choose('System')
        await flush()
        assert.match(container.textContent ?? '', /Appearance could not be changed/)
        assert.equal(theme().textContent, 'Light', 'the UI returns to the theme that was saved')
      } finally {
        connect()
      }
    },
    true
  )
})

test('Every page is listed under its group, and another page opens at the top', async () => {
  await withSettings(
    'general',
    (engine) => {
      engine.handlers.set('read_settings', () => ({ sequence: engine.snapshot.sequence, settings: [] }))
    },
    async ({ container, click }) => {
      const group = container.querySelector('nav[aria-label="Pages"] [role="group"][aria-label="App"]')
      assert.ok(group)
      assert.ok(container.querySelector('button[aria-label^="Preferred editor, "]'))
      const content = () => container.querySelector<HTMLElement>('[data-slot="settings-content"]')!
      content().scrollTop = 640
      const page = (name: string) =>
        [...group.querySelectorAll<HTMLButtonElement>('button')].find((button) => button.textContent === name)!
      await click(page('Appearance'))
      assert.ok(container.querySelector('[role="radiogroup"][aria-label="Theme"]'))
      assert.equal(container.querySelector('[data-slot="scene-preview"]'), null)
      assert.equal(content().scrollTop, 0)
      await click(page('Scene'))
      assert.ok(container.querySelector('[data-slot="scene-preview"]'))
      assert.equal(page('Scene').getAttribute('aria-current'), 'page')
    },
    true
  )
})

test('Own colors belong to one mode, and choosing a theme gives back the shown mode’s', async () => {
  const light = { accent: '#123456', background: '#ffffff', text: '#000000', sidebar: null }
  await withSettings(
    'appearance',
    (engine) => {
      engine.handlers.set('read_settings', () => ({
        sequence: engine.snapshot.sequence,
        settings: [
          { key: 'appearance', value: { mode: 'dark', colorTheme: 'midnight', contrast: 'high', lightColors: light } }
        ]
      }))
    },
    async ({ container, controller, click, flush }) => {
      const { act } = await import('react')
      const root = document.documentElement
      const stop = (await import('../src/app/appearance-root')).followAppearance(controller.source.appearance!)
      const token = (name: string) => root.style.getPropertyValue(`--theme-${name}`)
      const saved = () => controller.source.appearance!.read().draft
      const field = (name: string) =>
        container.querySelector<HTMLInputElement>(`input[aria-label="${name} color value"]`)!
      const accent = () => field('Accent')
      const type = (value: string, input = accent()) =>
        act(async () => {
          Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!.call(input, value)
          input.dispatchEvent(new window.Event('input', { bubbles: true }))
        })
      const leave = () =>
        act(async () => void accent().dispatchEvent(new window.FocusEvent('focusout', { bubbles: true })))
      try {
        await flush()
        assert.equal(saved().contrast, 100, 'the earlier High contrast switch is the most contrast')
        const usual = token('accent')
        assert.equal(accent().value.toLowerCase(), usual)
        await type('#ff5f')
        assert.equal(token('accent'), usual, 'an unfinished value changes nothing')
        await leave()
        assert.equal(accent().getAttribute('aria-invalid'), 'true')
        await type('FF5FA2')
        assert.equal(accent().getAttribute('aria-invalid'), null)
        await flush()
        assert.equal(token('accent'), '#ff5fa2')
        assert.deepEqual(saved().lightColors, light, 'light keeps its own')
        await type('#efe3d2', field('Sidebar'))
        await flush()
        assert.equal(root.dataset.sidebarTone, 'light')
        await click([...container.querySelectorAll('button')].find((b) => b.textContent === 'Follow background')!)
        await flush()
        assert.equal(saved().darkColors?.sidebar, null)
        assert.equal(token('sidebar'), '')
        const midnight = [...container.querySelectorAll<HTMLElement>('[aria-label="Theme"] button')].find(
          (item) => item.textContent === 'Midnight'
        )!
        await click(midnight)
        await flush()
        assert.equal(saved().darkColors, null)
        assert.deepEqual(saved().lightColors, light, 'the hidden mode is not touched')
        assert.equal(token('accent'), usual)
      } finally {
        stop()
        root.removeAttribute('style')
        root.classList.remove('dark')
        delete root.dataset.mode
      }
    },
    true
  )
})

test('Archive offers a retry when automatic archive preferences cannot load', async () => {
  let failed = true
  await withSettings(
    'archive',
    (engine) => {
      engine.handlers.set('read_settings', () => {
        if (failed) throw new Error('Settings are unavailable')
        return { sequence: engine.snapshot.sequence, settings: [{ key: 'general.archiveAfterInactiveDays', value: 7 }] }
      })
    },
    async ({ container, click, flush }) => {
      const retry = [...container.querySelectorAll('button')].find(
        (button) => button.textContent === 'Retry reading settings'
      )
      assert.ok(retry)
      failed = false
      await click(retry)
      await flush()
      assert.ok(container.querySelector('button[aria-label="Archive inactive sessions after, 7 days"]'))
      assert.equal(retry.isConnected, false)
    },
    true
  )
})

test('Escape dismisses the archive period menu before closing the Settings dialog', async () => {
  await withSettings(
    'archive',
    (engine) => {
      engine.handlers.set('read_settings', () => ({
        sequence: engine.snapshot.sequence,
        settings: [{ key: 'general.archiveAfterInactiveDays', value: 7 }]
      }))
    },
    async ({ container, closed }) => {
      const { act } = await import('react')
      const field = container.querySelector<HTMLButtonElement>(
        'button[aria-label="Archive inactive sessions after, 7 days"]'
      )
      assert.ok(field)
      const key = (target: Element, key: string) =>
        act(async () => {
          target.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
        })
      field.focus()
      await key(field, 'Enter')
      const option = container.querySelector('[role="menuitemradio"]')
      assert.ok(option)
      await key(option, 'Escape')
      assert.equal(closed(), false)
      assert.equal(container.querySelector('[role="menuitemradio"]'), null)
      assert.equal(field.textContent, '7 days')
      await key(field, 'Escape')
      assert.equal(closed(), true)
    },
    true
  )
})
