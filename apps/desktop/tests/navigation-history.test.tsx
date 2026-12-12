import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type { Command } from '../src/generated/contracts'

type Engine = {
  addSession(id: string): void
  decide: (command: Command) => string | undefined
  dispatched: Command[]
  hold(match: (call: { name: string; args: { command?: Command } }) => boolean): { release(): void }
}
type Harness = {
  ScriptedEngine: new () => Engine
  openRealController(engine: Engine): Promise<{ controller: SessionController; close(): void }>
  settle(): Promise<void>
}
const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href

// Vite serves the provider marks' SVG files as URLs.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

async function mountScreen() {
  const { window } = new JSDOM('<!doctype html><div id="root"></div>', {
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
    matches: false,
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
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { ScriptedEngine, openRealController, settle } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine()
  for (const id of ['a', 'b', 'c']) engine.addSession(id)
  const app = await openRealController(engine)
  const root = createRoot(document.getElementById('root')!)
  const act = async (action: () => void) => {
    await React.act(async () => {
      action()
      await settle()
    })
  }
  await act(() =>
    root.render(
      <TooltipProvider>
        <SessionScreen controller={app.controller} />
      </TooltipProvider>
    )
  )

  const click = (control: HTMLElement | null) => {
    assert.ok(control && !control.matches(':disabled'), `${control?.getAttribute('aria-label')} is available`)
    return act(() => control.click())
  }
  const button = (label: 'Back' | 'Forward') =>
    document.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!
  const draft = () =>
    document.querySelector<HTMLTextAreaElement>('[data-slot="new-session"] textarea[aria-label="Message"]')
  return {
    document,
    act,
    button,
    click,
    engine,
    open: (id: string) => click(document.querySelector<HTMLElement>(`[data-session-row-id="${id}"] [role="button"]`)),
    selected: () =>
      document
        .querySelector('[data-session-row-id] [aria-current="true"]')
        ?.closest<HTMLElement>('[data-session-row-id]')?.dataset.sessionRowId,
    draft,
    typeDraft: (text: string) =>
      act(() => {
        const message = draft()
        assert.ok(message, 'the New session composer is visible')
        Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, 'value')!.set!.call(message, text)
        message.dispatchEvent(new window.Event('input', { bubbles: true }))
      }),
    async close() {
      await React.act(async () => root.unmount())
      app.close()
      for (const [name, descriptor] of saved) {
        if (descriptor) Object.defineProperty(globalThis, name, descriptor)
        else Reflect.deleteProperty(globalThis, name)
      }
      window.close()
    }
  }
}

const selects = (command: Command | undefined, id: string | null) =>
  command?.kind === 'selectSession' && command.sessionId === id

test('Back waits for selection and Forward still opens the places ahead of it', async () => {
  const screen = await mountScreen()
  const { engine, act, button, click, open, selected, draft, typeDraft } = screen
  let held: { release(): void } | undefined
  try {
    await typeDraft('Keep this unsent draft')
    await open('a')
    await open('b')
    assert.equal(selected(), 'b')
    held = engine.hold(({ name, args }) => name === 'dispatch' && selects(args.command, 'a'))
    await click(button('Back'))
    assert.equal(engine.dispatched.filter((command) => selects(command, 'a')).length, 2, 'Back asks to select A')
    assert.equal(selected(), 'b', 'the currently open Session remains selected while the receipt is delayed')

    await act(held.release)
    assert.equal(selected(), 'a')
    assert.equal(button('Forward').disabled, false, 'the delayed Back leaves B in Forward history')

    await click(button('Back'))
    const message = draft()
    assert.ok(message, 'the original New session is one step back from A')
    assert.equal(message.value, 'Keep this unsent draft')
    assert.equal(screen.document.activeElement, message, 'returning to New session focuses its draft')
    await click(button('Forward'))
    assert.equal(selected(), 'a')
    await click(button('Forward'))
    assert.equal(selected(), 'b')
    assert.equal(button('Forward').disabled, true)
  } finally {
    held?.release()
    await screen.close()
  }
})

test('a refused Back keeps the selected Session and can be retried', async () => {
  const screen = await mountScreen()
  const { engine, button, click, open, selected } = screen
  try {
    await open('a')
    await open('b')
    engine.decide = (command) => (selects(command, 'a') ? 'Selection temporarily unavailable' : undefined)
    await click(button('Back'))
    assert.equal(selected(), 'b')
    assert.equal(button('Forward').disabled, true)

    engine.decide = () => undefined
    await click(button('Back'))
    assert.equal(selected(), 'a')
    await click(button('Forward'))
    assert.equal(selected(), 'b')
  } finally {
    await screen.close()
  }
})

test('opening a different Session supersedes a Back still waiting for its receipt', async () => {
  const screen = await mountScreen()
  const { engine, act, button, click, open, selected } = screen
  let held: { release(): void } | undefined
  try {
    await open('a')
    await open('b')
    held = engine.hold(({ name, args }) => name === 'dispatch' && selects(args.command, 'a'))
    await click(button('Back'))
    await open('c')
    assert.equal(selected(), 'b')
    await act(held.release)
    assert.equal(selected(), 'c')
    assert.equal(button('Forward').disabled, true)
    await click(button('Back'))
    assert.equal(selected(), 'b', 'Back returns to the place left for C')
  } finally {
    held?.release()
    await screen.close()
  }
})
