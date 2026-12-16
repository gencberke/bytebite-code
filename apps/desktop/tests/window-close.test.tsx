import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import React, { type ReactNode } from 'react'
import type { SessionController } from '../src/app/session-controller'
import type { Command, SettingsSnapshot, Snapshot } from '../src/generated/contracts'
import type { RealWindowClose } from '../src/real-source/window-close-source'

// Closing the last window (window-close-and-quit spec, GEN-76): the saved close preference in
// Settings → General, and the confirmation the host asks for when a close would stop live work.

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type CallArgs = { command?: Command; [name: string]: unknown }
type Engine = {
  decide: (command: Command) => string | undefined
  fail(match: (call: { name: string; args: CallArgs }) => boolean, error: unknown): () => void
  handlers: Map<string, (args: CallArgs) => unknown>
  snapshot: Snapshot
  dispatched: Command[]
}
type Transport = {
  invoke(name: string, args: CallArgs): Promise<unknown>
  listen?(name: string, handler: (event: { payload: unknown }) => void): () => void
}
type Harness = {
  ScriptedEngine: new () => Engine
  openRealController(engine: Engine): Promise<{
    controller: SessionController
    source: { settingsStore: { load(): Promise<unknown> } }
    close(): void
  }>
  importRealSource<T>(load: () => Promise<T>): Promise<T>
  connectTransport(transport: Transport): void
  disconnectTransport(): void
}
const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

type Page = {
  body: HTMLElement
  document: Document
  render(node: ReactNode): Promise<void>
  act(action: () => void | Promise<void>): Promise<void>
  flush(): Promise<void>
}

async function withPage(run: (page: Page) => Promise<void>) {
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
  // JSX in this file uses the React imported above.
  const { createRoot } = await import('react-dom/client')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const root = createRoot(window.document.getElementById('root')!)
  const act = async (action: () => void | Promise<void>) => React.act(async () => action())
  try {
    await run({
      body: window.document.body,
      document: window.document,
      render: (node) => act(() => root.render(<TooltipProvider>{node}</TooltipProvider>)),
      act,
      flush: async () => {
        for (let round = 0; round < 20; round++) await React.act(() => setImmediate())
        // A dialog returns focus on a timer after it closes.
        await React.act(() => new Promise((resolve) => setTimeout(resolve, 10)))
      }
    })
  } finally {
    await act(() => root.unmount())
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
}

const key = 'general.keepRunning'
const label = 'Keep sessions running when the window closes'

test('the close preference shows the saved value, and a refused save shows the saved value again until Retry', async () => {
  await withPage(async ({ body, render, act, flush }) => {
    const { ScriptedEngine, openRealController } = (await import(harnessUrl)) as Harness
    const { SettingsScreen } = await import('../src/screens/settings-screen')
    const { ProviderUpdateRequests } = await import('../src/app/provider-update-requests')
    const engine = new ScriptedEngine()
    let persisted: boolean | undefined
    engine.handlers.set('read_settings', (): SettingsSnapshot => ({
      sequence: engine.snapshot.sequence,
      settings: persisted === undefined ? [] : [{ key, value: persisted }]
    }))
    let refusal: string | undefined
    engine.decide = (command) => {
      if (command.kind !== 'saveSetting' || command.setting.key !== key) return
      if (refusal) return refusal
      persisted = command.setting.value as boolean
      engine.snapshot = { ...engine.snapshot, sequence: engine.snapshot.sequence + 1 }
    }
    const app = await openRealController(engine)
    try {
      await app.source.settingsStore.load()
      const { controller } = app
      const updateRequests = new ProviderUpdateRequests(controller.action, controller.commandId, () =>
        controller.source.providers?.read()
      )
      await render(
        <SettingsScreen
          controller={controller}
          page="sessions"
          onPageChange={() => undefined}
          onClose={() => undefined}
          updateRequests={updateRequests}
        />
      )
      await flush()
      const toggle = () => body.querySelector<HTMLButtonElement>(`[aria-label="${label}"]`)
      const checked = () => toggle()?.getAttribute('aria-checked')
      const saves = () =>
        engine.dispatched.filter((command) => command.kind === 'saveSetting' && command.setting.key === key)
      assert.equal(checked(), 'true', 'with nothing saved, work continues when the window closes')

      await act(() => toggle()!.click())
      await flush()
      assert.equal(persisted, false, 'turning it off saves false')
      assert.equal(checked(), 'false', 'the switch shows the saved value')

      refusal = 'The close preference could not be saved.'
      await act(() => toggle()!.click())
      await flush()
      assert.equal(saves().length, 2)
      assert.equal(persisted, false)
      assert.equal(checked(), 'false', 'a refused save shows the saved value again')
      assert.match(body.textContent ?? '', /The close preference could not be saved\./)

      refusal = undefined
      const retry = [...body.querySelectorAll('button')].find((button) => button.textContent === 'Retry save')
      assert.ok(retry, 'the refusal offers Retry')
      await act(() => retry.click())
      await flush()
      assert.equal(saves().length, 3, 'Retry sends the refused choice again')
      assert.equal(persisted, true)
      assert.equal(checked(), 'true')
      assert.doesNotMatch(body.textContent ?? '', /could not be saved/)
    } finally {
      app.close()
    }
  })
})

test('turning the close preference again after a lost save resends that save and never shows an unsent choice', async () => {
  await withPage(async ({ body, render, act, flush }) => {
    const { ScriptedEngine, openRealController } = (await import(harnessUrl)) as Harness
    const { SettingsScreen } = await import('../src/screens/settings-screen')
    const { ProviderUpdateRequests } = await import('../src/app/provider-update-requests')
    const engine = new ScriptedEngine()
    let persisted: boolean | undefined
    engine.handlers.set('read_settings', (): SettingsSnapshot => ({
      sequence: engine.snapshot.sequence,
      settings: persisted === undefined ? [] : [{ key, value: persisted }]
    }))
    let refusal: string | undefined
    engine.decide = (command) => {
      if (command.kind !== 'saveSetting' || command.setting.key !== key) return
      if (refusal) return refusal
      persisted = command.setting.value as boolean
      engine.snapshot = { ...engine.snapshot, sequence: engine.snapshot.sequence + 1 }
    }
    const app = await openRealController(engine)
    try {
      await app.source.settingsStore.load()
      const { controller } = app
      const updateRequests = new ProviderUpdateRequests(controller.action, controller.commandId, () =>
        controller.source.providers?.read()
      )
      await render(
        <SettingsScreen
          controller={controller}
          page="sessions"
          onPageChange={() => undefined}
          onClose={() => undefined}
          updateRequests={updateRequests}
        />
      )
      await flush()
      const toggle = () => body.querySelector<HTMLButtonElement>(`[aria-label="${label}"]`)
      const checked = () => toggle()?.getAttribute('aria-checked')
      const retry = () => [...body.querySelectorAll('button')].find((button) => button.textContent === 'Retry save')
      const lost = engine.fail(
        (call) => call.name === 'dispatch' && call.args.command?.kind === 'saveSetting',
        new Error('The engine did not answer.')
      )

      // The save is lost on the way: the switch shows the saved value and offers Retry.
      await act(() => toggle()!.click())
      await flush()
      assert.equal(checked(), 'true')
      assert.ok(retry(), 'a lost save offers Retry')

      // Turning it off again resends the lost save; lost again, the switch still shows what is saved.
      await act(() => toggle()!.click())
      await flush()
      assert.equal(checked(), 'true', 'the switch never shows a choice that was not saved')
      assert.ok(retry())
      lost()

      // Retry after a refusal still shows the saved value and offers Retry again.
      refusal = 'The close preference could not be saved.'
      await act(() => retry()!.click())
      await flush()
      assert.equal(checked(), 'true')
      assert.match(body.textContent ?? '', /The close preference could not be saved\./)
      assert.ok(retry(), 'the refusal offers Retry')

      refusal = undefined
      await act(() => retry()!.click())
      await flush()
      assert.equal(persisted, false)
      assert.equal(checked(), 'false')
      assert.doesNotMatch(body.textContent ?? '', /could not be saved/)
    } finally {
      app.close()
    }
  })
})

test('the close confirmation quits only on Quit; Cancel and Escape leave the window and return focus', async () => {
  await withPage(async ({ body, document, render, act, flush }) => {
    const { importRealSource, connectTransport, disconnectTransport } = (await import(harnessUrl)) as Harness
    const { RealWindowClose: Source } = await importRealSource(
      () => import('../src/real-source/window-close-source.ts')
    )
    const { WindowCloseConfirmation } = await import('../src/screens/window-close-confirmation')
    const calls: string[] = []
    const handlers = new Map<string, (event: { payload: unknown }) => void>()
    connectTransport({
      invoke: async (name) => {
        calls.push(name)
      },
      listen: (name, handler) => {
        handlers.set(name, handler)
        return () => handlers.delete(name)
      }
    })
    let source: RealWindowClose | undefined
    try {
      source = new Source()
      await flush()
      await render(
        <>
          <button type="button">Composer</button>
          <WindowCloseConfirmation source={source} />
        </>
      )
      const composer = body.querySelector<HTMLButtonElement>('button')!
      const dialog = () => body.querySelector<HTMLElement>('[role="dialog"], [role="alertdialog"]')
      // Never hand a DOM node to assert: inspecting one walks the whole JSDOM window.
      const focused = () => document.activeElement?.textContent ?? String(document.activeElement)
      const button = (text: string) =>
        [...(dialog()?.querySelectorAll('button') ?? [])].find((element) => element.textContent === text)
      const ask = async () => {
        await act(() => composer.focus())
        // The host asks when the last window closes with live work and the preference off.
        await act(() => handlers.get('window-close-confirmation')?.({ payload: null }))
        await flush()
        assert.ok(dialog(), 'the confirmation is open')
        assert.ok(dialog()!.contains(document.activeElement), 'focus moves into the confirmation')
      }
      assert.ok(!dialog(), 'nothing is asked before the host asks')

      await ask()
      assert.match(dialog()!.textContent ?? '', /Stop running work and quit\?/)
      await act(() => button('Cancel')!.click())
      await flush()
      assert.ok(!dialog(), 'Cancel closes the confirmation')
      assert.ok(document.activeElement === composer, `focus returns where it was, not to ${focused()}`)

      await ask()
      await act(() => {
        document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
      })
      await flush()
      assert.ok(!dialog(), 'Escape means Cancel')
      assert.ok(document.activeElement === composer, `focus returns after Escape, not to ${focused()}`)
      assert.deepEqual(calls, [], 'neither Cancel nor Escape asks the host to quit')

      await ask()
      await act(() => button('Quit')!.click())
      await flush()
      assert.deepEqual(calls, ['confirm_window_close'], 'Quit asks the host to close and shut down')
      assert.ok(!dialog(), 'the confirmation closes on Quit')
    } finally {
      source?.close()
      disconnectTransport()
    }
  })
})
