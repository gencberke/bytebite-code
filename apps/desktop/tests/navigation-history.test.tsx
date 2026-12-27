import type { RemotePeer } from '../src/remote-source/peer'
import type { SessionSummary } from '../src/generated/contracts'
import type { ClientState, RemoteClient } from '../src/app/remote-client'
import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type { Command } from '../src/generated/contracts'

type Engine = {
  addSession(id: string): void
  decide: (command: Command) => string | { sessionId: string } | undefined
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

async function mountScreen(paired = false) {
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
    AbortController: window.AbortController,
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
  const { isMacPlatform } = await import('../src/lib/platform-keys')
  const { EnvironmentWorkspace } = await import('../src/screens/environment-workspace')
  const listeners = new Set<() => void>()
  let clientState: ClientState = { peers: [] }
  const chosen: (string | undefined)[] = []
  const publish = (next: ClientState) => {
    clientState = next
    for (const listener of listeners) listener()
  }
  const client = {
    choose: (grantId?: string) => {
      chosen.push(grantId)
      publish({ ...clientState, peer: clientState.peers.find((peer) => peer.grantId === grantId) })
    },
    read: () => clientState,
    subscribe: (listener: () => void) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    }
  } as unknown as RemoteClient
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { ScriptedEngine, openRealController, settle } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine()
  for (const id of ['a', 'b', 'c']) engine.addSession(id)
  const app = await openRealController(engine)
  const root = createRoot(document.getElementById('root')!)
  const act = async (action: () => void | Promise<void>) => {
    await React.act(async () => {
      await action()
      await settle()
    })
  }
  await act(() =>
    root.render(
      <TooltipProvider>
        {paired ? (
          <EnvironmentWorkspace controller={app.controller} client={client} saveDownload={async () => {}} />
        ) : (
          <SessionScreen controller={app.controller} />
        )}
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
  const pane = (id: string) => {
    const group = document
      .querySelector(`[data-tab-id="${id}"][data-current]`)
      ?.closest<HTMLElement>('[data-session-pane]')
    assert.ok(group, `a pane is showing ${id}`)
    return group
  }
  const composer = (group: ParentNode = document) => {
    const field = group.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')
    assert.ok(field, 'a message field is visible')
    return field
  }
  const type = (message: HTMLTextAreaElement, text: string) =>
    act(() => {
      message.focus()
      Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, 'value')!.set!.call(message, text)
      message.dispatchEvent(new window.Event('input', { bubbles: true }))
    })
  // JSDOM has no layout or hit testing. Exercise the app's real window gesture, including release.
  const dragRow = (id: string, field?: HTMLTextAreaElement, openPane?: HTMLElement) =>
    act(async () => {
      const row = document.querySelector<HTMLElement>(`[data-session-row-id="${id}"] [role="button"]`)!
      const target =
        field ??
        openPane?.querySelector<HTMLElement>('[data-slot="session-conversation"]') ??
        document.querySelector<HTMLElement>('[data-slot="app-panel"] main')!
      const hit = document.elementFromPoint
      const measure = target.getBoundingClientRect
      document.elementFromPoint = () => target
      target.getBoundingClientRect = () => new window.DOMRect(200, 50, 800, 600)
      const pointer = (name: string, clientX: number, clientY: number) => {
        const event = new window.MouseEvent(name, {
          bubbles: true,
          button: 0,
          buttons: name === 'pointerup' ? 0 : 1,
          clientX,
          clientY
        })
        row.dispatchEvent(Object.assign(event, { pointerId: 1, isPrimary: true, pointerType: 'mouse' }))
      }
      const canStartSelection = () =>
        target.dispatchEvent(new window.Event('selectstart', { bubbles: true, cancelable: true }))
      try {
        pointer('pointerdown', 100, 120)
        assert.equal(canStartSelection(), false, 'selection cannot start before crossing the drag threshold')
        if (field) {
          pointer('pointermove', 600, 600)
          assert.ok(field.closest('[data-reference-drop]'))
        } else {
          for (const [direction, x, y] of [
            ['left', 210, 350],
            ['top', 600, 60],
            ['bottom', 600, 640],
            ['right', 990, 350]
          ] as const) {
            pointer('pointermove', x, y)
            // Later moves are coalesced into the next animation frame.
            await new Promise(requestAnimationFrame)
            assert.equal(
              document.querySelector('[data-split-preview]')?.getAttribute('data-split-preview'),
              openPane ? 'pane' : direction
            )
          }
        }
        assert.equal(canStartSelection(), false, 'dragging across the conversation cannot select its text')
        pointer('pointerup', field ? 600 : 990, field ? 600 : 350)
        assert.equal(canStartSelection(), true, 'text selection works again after release')
        assert.equal(document.querySelector('[data-split-preview], [data-reference-drop], [data-dragging-tab]'), null)
      } finally {
        document.elementFromPoint = hit
        target.getBoundingClientRect = measure
      }
    })
  return {
    controller: app.controller,
    document,
    pane,
    composer,
    type,
    dragRow,
    chosen,
    shortcut: (key: string) =>
      act(() => {
        window.dispatchEvent(
          new window.KeyboardEvent('keydown', {
            key,
            bubbles: true,
            cancelable: true,
            metaKey: isMacPlatform,
            ctrlKey: !isMacPlatform
          })
        )
      }),
    setPeers: (peers: RemotePeer[], status: ClientState['status'], known = status?.snapshot) =>
      act(() =>
        publish({ status, known, peers, peer: peers.find((peer) => peer.grantId === clientState.peer?.grantId) })
      ),
    switchEnvironment: (paired: boolean) =>
      act(() => {
        const offline = async (): Promise<never> => {
          throw new Error('offline')
        }
        const peer = {
          accountId: 'account',
          hostId: 'host',
          deviceId: 'client',
          grantId: 'grant',
          label: 'Other computer',
          cursor: '1',
          online: false,
          scopes: ['read' as const],
          agent: offline,
          io: offline
        }
        clientState = paired ? { peers: [peer], peer } : { peers: [] }
        for (const listener of listeners) listener()
      }),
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
    typeDraft: (text: string) => type(draft()!, text),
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
    assert.equal(button('Back').disabled, true, 'nothing before the first place')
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

test('opening a reference to a visible session moves keyboard focus without losing either draft', async () => {
  const screen = await mountScreen()
  const { document, act, open, selected, pane, composer, type, dragRow } = screen
  try {
    await open('a')
    await type(composer(), 'Keep A')
    await dragRow('b')
    await type(composer(pane('b')), 'Keep B')
    await dragRow('a', composer(pane('b')))
    const link = pane('b').querySelector<HTMLElement>('[aria-label="Open session a"]')!
    await act(() => {
      link.click()
      link.focus()
    })
    assert.equal(selected(), 'a')
    assert.equal(pane('a').dataset.paneActive, 'true')
    assert.equal(document.activeElement === composer(pane('a')), true, 'focus follows the reference')
    assert.equal(composer(pane('a')).value, 'Keep A')
    assert.equal(composer(pane('b')).value, 'Keep B')
    await open('b')
    assert.equal(document.activeElement === composer(pane('b')), true, 'keyboard focus leaves the other draft')
  } finally {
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

test('Back skips a sidebar selection superseded before navigation settles', async () => {
  const screen = await mountScreen()
  const { engine, act, button, click, open, selected } = screen
  const first = engine.hold(({ name, args }) => name === 'dispatch' && selects(args.command, 'b'))
  const last = engine.hold(({ name, args }) => name === 'dispatch' && selects(args.command, 'c'))
  try {
    await open('a')
    await open('b')
    await open('c')
    assert.equal(selected(), 'a', 'the first selection is still waiting')
    await act(first.release)
    assert.ok(
      engine.dispatched.some((command) => selects(command, 'c')),
      'the newer selection is also in flight'
    )
    await act(last.release)
    assert.equal(selected(), 'c')
    await click(button('Back'))
    assert.equal(selected(), 'a', 'Back returns to the Session that was open before both clicks')
    await click(button('Forward'))
    assert.equal(selected(), 'c')
  } finally {
    first.release()
    last.release()
    await screen.close()
  }
})

test('closing the current tab keeps the tab and keyboard focus if its neighbor refuses selection', async () => {
  const screen = await mountScreen()
  const { document, engine, click, open, selected } = screen
  const tab = (id: string) => document.querySelector<HTMLElement>(`[data-slot="session-tab"][data-tab-id="${id}"]`)
  const current = () =>
    document.querySelector('[aria-label="Open sessions"] [aria-current="page"]')?.closest('[data-tab-id]')
  try {
    await open('a')
    await click(document.querySelector('button[aria-label="New session tab"]'))
    await open('b')
    await click(tab('a')?.querySelector('button[title]') ?? null)
    assert.equal(current(), tab('a'))

    engine.decide = (command) => (selects(command, 'b') ? 'Selection temporarily unavailable' : undefined)
    const close = tab('a')?.querySelector<HTMLButtonElement>('button[aria-label="Close a"]')
    assert.ok(close)
    close.focus()
    await click(close)
    assert.equal(selected(), 'a')
    assert.equal(current()?.getAttribute('data-tab-id'), 'a', 'the conversation still has a current tab')
    assert.equal(document.activeElement, close, 'the same close control can be retried from the keyboard')

    engine.decide = () => undefined
    await click(close)
    assert.equal(selected(), 'b')
    assert.equal(current(), tab('b'))
    assert.equal(tab('a'), null)
  } finally {
    await screen.close()
  }
})

test('a middle click closes its tab, but not from the tab menu or on the lone draft', async () => {
  const screen = await mountScreen()
  const { document, act, click, open, selected } = screen
  const { MouseEvent } = document.defaultView!
  const tab = (id: string) => document.querySelector<HTMLElement>(`[data-slot="session-tab"][data-tab-id="${id}"]`)
  const tabs = () =>
    Array.from(document.querySelectorAll<HTMLElement>('[data-slot="session-tab"]'), (tab) => tab.dataset.tabId)
  const send = (target: Element | null | undefined, type: string, button: number) => {
    assert.ok(target)
    return act(() => void target.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, button })))
  }
  try {
    await open('a')
    await click(document.querySelector('button[aria-label="New session tab"]'))
    await open('b')
    assert.deepEqual(tabs(), ['a', 'b'])

    await send(tab('a')?.querySelector('button[title]'), 'auxclick', 2)
    assert.deepEqual(tabs(), ['a', 'b'], 'the right button closes nothing')
    await send(tab('a')?.querySelector('button[aria-label^="Session actions: "]'), 'pointerdown', 0)
    await send(document.querySelector('[role="menuitem"]'), 'auxclick', 1)
    assert.deepEqual(tabs(), ['a', 'b'], 'the open menu is not the tab')

    const press = new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 1 })
    await act(() => void tab('a')!.querySelector('button[title]')!.dispatchEvent(press))
    assert.ok(press.defaultPrevented, 'the press does not start autoscroll, which would swallow the click')
    await send(tab('a')?.querySelector('button[title]'), 'auxclick', 1)
    assert.deepEqual(tabs(), ['b'])
    assert.equal(selected(), 'b', 'closing another tab leaves the selection alone')

    await send(tab('b')?.querySelector('button[title]'), 'auxclick', 1)
    assert.equal(selected(), undefined)
    const draft = tabs()
    assert.equal(draft.length, 1, 'the last tab leaves the draft')
    await send(tab(draft[0]!)?.querySelector('button[title]'), 'auxclick', 1)
    assert.deepEqual(tabs(), draft)
  } finally {
    await screen.close()
  }
})

test('a refused New session tab does not make the next sidebar Session open beside the current tab', async () => {
  const screen = await mountScreen()
  const { document, engine, click, open, selected } = screen
  const tabs = () =>
    Array.from(document.querySelectorAll<HTMLElement>('[data-slot="session-tab"]'), (tab) => tab.dataset.tabId)
  try {
    await open('a')
    engine.decide = (command) => (selects(command, null) ? 'Selection temporarily unavailable' : undefined)
    await click(document.querySelector('button[aria-label="New session tab"]'))
    assert.equal(selected(), 'a')
    assert.deepEqual(tabs(), ['a'])

    engine.decide = () => undefined
    await open('b')
    assert.equal(selected(), 'b')
    assert.deepEqual(tabs(), ['b'])
  } finally {
    await screen.close()
  }
})

test('a refused split preserves A, then a sidebar drop edits only the inactive pane and survives closing it', async () => {
  const screen = await mountScreen()
  const { document, engine, open, selected, click, pane, composer, type, dragRow } = screen
  const link = '[aria-label="Session references"] [aria-label="Open session c"]'
  try {
    await open('a')
    await type(composer(), 'A in progress')
    engine.decide = (command) => (selects(command, 'b') ? 'Selection temporarily unavailable' : undefined)
    await dragRow('b')
    assert.equal(engine.dispatched.filter((command) => selects(command, 'b')).length, 1)
    assert.equal(document.querySelector('[data-session-pane]'), null)
    assert.equal(selected(), 'a')
    assert.equal(composer().value, 'A in progress')

    engine.decide = () => undefined
    await dragRow('b')
    assert.equal(selected(), 'b')
    assert.equal(composer(pane('a')).value, 'A in progress')
    assert.equal(composer(pane('b')).value, '')
    await type(composer(pane('b')), 'B in progress')
    const before = engine.dispatched.length
    await dragRow('c', composer(pane('a')))
    assert.equal(pane('a').querySelectorAll(link).length, 1)
    assert.equal(pane('b').querySelector(link), null)
    assert.equal(composer(pane('a')).value, 'A in progress')
    assert.equal(composer(pane('b')).value, 'B in progress')
    assert.equal(selected(), 'b')
    assert.deepEqual(engine.dispatched.slice(before), [], 'dropping a reference neither selects nor sends')

    await click(pane('a').querySelector('button[aria-label="Close pane"]'))
    assert.equal(document.querySelector('[data-session-pane]'), null)
    assert.equal(selected(), 'b')
    assert.equal(composer().value, 'B in progress')
    await open('a')
    assert.equal(composer().value, 'A in progress')
    assert.equal(document.querySelectorAll(link).length, 1)
    await click(document.querySelector(link))
    assert.equal(selected(), 'c')
    await open('b')
    assert.equal(composer().value, 'B in progress')
  } finally {
    await screen.close()
  }
})

test('a third Session dropped beside two panes opens as a tab in the pane under the pointer', async () => {
  const screen = await mountScreen()
  const { document, engine, open, selected, click, pane, composer, type, dragRow } = screen
  try {
    await open('a')
    await type(composer(), 'A in progress')
    await dragRow('b')
    await type(composer(pane('b')), 'B in progress')
    const target = pane('a')
    engine.decide = (command) => (selects(command, 'c') ? 'Selection temporarily unavailable' : undefined)
    await dragRow('c', undefined, target)
    assert.equal(document.querySelector('[data-tab-id="c"]'), null, 'a refused drop changes neither pane')

    engine.decide = () => undefined
    await dragRow('c', undefined, target)
    assert.equal(document.querySelectorAll('[data-session-pane]').length, 2)
    assert.equal(selected(), 'c')
    assert.equal(pane('c'), target)
    assert.equal(composer(pane('b')).value, 'B in progress')
    await click(target.querySelector('[data-tab-id="a"] button'))
    assert.equal(composer(pane('a')).value, 'A in progress')
    await click(pane('b').querySelector('button[aria-label="Close pane"]'))
    assert.equal(document.querySelector('[data-session-pane]'), null)
    assert.equal(document.querySelectorAll('[data-tab-id]').length, 2, 'the remaining pane keeps both tabs')
    assert.equal(composer().value, 'A in progress')
  } finally {
    await screen.close()
  }
})

test('a delayed selection in A cannot take C or focus back from B', async () => {
  const screen = await mountScreen()
  const { document, engine, act, open, selected, pane, composer, type, dragRow } = screen
  let held: { release(): void } | undefined
  try {
    await open('a')
    await type(composer(), 'Retain A')
    await dragRow('b')
    await type(composer(pane('b')), 'Retain B')
    await act(() => composer(pane('a')).focus())
    assert.equal(selected(), 'a')
    let first = true
    held = engine.hold(({ name, args }) => {
      if (!first || name !== 'dispatch' || !selects(args.command, 'c')) return false
      first = false
      return true
    })
    await open('c')
    assert.equal(first, false, 'A has requested C')
    assert.equal(selected(), 'a')
    await act(() => composer(pane('b')).focus())
    assert.equal(selected(), 'b')
    await open('c')
    assert.equal(selected(), 'c', 'B opens C while A is still waiting')
    const destination = composer(pane('c'))
    await act(() => destination.focus())
    await act(held.release)
    assert.equal(selected(), 'c')
    assert.equal(document.activeElement, destination, 'the delayed receipt leaves keyboard focus in C')
    assert.equal(pane('c').dataset.paneActive, 'true')
    assert.equal(document.querySelectorAll('[data-tab-id="c"]').length, 1)
    assert.equal(composer(pane('a')).value, 'Retain A')
    assert.equal(composer(pane('c')).value, '')
    await open('b')
    assert.equal(composer(pane('b')).value, 'Retain B')
    assert.equal(composer(pane('a')).value, 'Retain A')
  } finally {
    held?.release()
    await screen.close()
  }
})

for (const created of ['a', 'c']) {
  test(`a first send creating ${created} settles during a neighbor's selection of C`, async () => {
    const screen = await mountScreen()
    const { controller, document, engine, act, open, selected, pane, composer, type, dragRow } = screen
    const first = engine.hold(({ name, args }) => name === 'dispatch' && args.command?.kind === 'startSession')
    const pending = engine.hold(({ name, args }) => name === 'dispatch' && selects(args.command, 'c'))
    // The new Session can already be in the sidebar before its receipt returns.
    engine.decide = (command) => (command.kind === 'startSession' ? { sessionId: created } : undefined)
    try {
      await dragRow('b')
      await type(composer(pane('#new-session')), 'Create this once')
      await act(() => {
        void controller.send()
      })
      assert.equal(engine.dispatched.filter((command) => command.kind === 'startSession').length, 1)
      await type(composer(pane('b')), 'Keep B')
      await open('c')
      assert.equal(selected(), 'b')
      await act(first.release)
      await act(pending.release)
      assert.equal(selected(), 'c')
      assert.equal(pane('c').dataset.paneActive, 'true')
      assert.equal(document.querySelectorAll('[data-tab-id="c"]').length, 1)
      assert.equal(document.querySelectorAll('[data-tab-id="#new-session"]').length, 0)
      if (created === 'a') assert.ok(pane('a'))
      await open('b')
      assert.equal(composer(pane('b')).value, 'Keep B')
      assert.equal(engine.dispatched.filter((command) => command.kind === 'startSession').length, 1)
    } finally {
      first.release()
      pending.release()
      await screen.close()
    }
  })
}

test('a late first message receipt fills the draft tab without dismissing Settings', async () => {
  const screen = await mountScreen()
  const { controller, document, engine, act, click, composer, type } = screen
  const first = engine.hold(({ name, args }) => name === 'dispatch' && args.command?.kind === 'startSession')
  engine.decide = (command) => (command.kind === 'startSession' ? { sessionId: 'a' } : undefined)
  try {
    await type(composer(), 'Keep my settings open')
    await act(() => {
      void controller.send()
    })
    assert.equal(engine.dispatched.filter((command) => command.kind === 'startSession').length, 1)
    await click(document.querySelector<HTMLButtonElement>('button[aria-label="Settings"]'))
    const covered = () => document.querySelector('[data-slot="main-frame"]')!.hasAttribute('inert')
    assert.ok(covered())
    await act(first.release)
    assert.ok(covered(), 'the receipt cannot replace the page the user just opened')
    assert.equal(controller.read().selected, 'a')
  } finally {
    first.release()
    await screen.close()
  }
})

test('Settings opens in a tab over the Session, which keeps its draft and returns by its row, Back or Escape', async () => {
  const screen = await mountScreen()
  const { document, act, button, click, composer, open, selected, type } = screen
  const page = () => document.querySelector('[data-slot="settings-page"]')
  const tab = () => document.querySelector<HTMLElement>('[data-slot="session-tab"][data-tab-id="#settings"]')
  const covered = () => document.querySelector('[data-slot="main-frame"]')!.hasAttribute('inert')
  const gear = () => document.querySelector<HTMLButtonElement>('button[aria-label="Settings"]')
  const show = async () => {
    await click(gear())
    await act(() => new Promise((resolve) => setTimeout(resolve, 20)))
    assert.ok(page() && covered(), 'Settings covers the Session')
    assert.ok(tab()?.hasAttribute('data-current'), 'its tab is current')
  }
  try {
    await open('a')
    const message = composer()
    await type(message, 'Keep this unsent message')
    await show()
    assert.equal(document.querySelector('[role="dialog"]'), null)
    assert.equal(document.querySelectorAll('[data-session-row-id]').length, 3, 'the sidebar stays in reach')

    await open('a')
    assert.equal(page(), null, 'the row of the covered Session returns to it')
    assert.equal(covered(), false)
    assert.equal(composer(), message, 'the Session stayed mounted')
    assert.equal(message.value, 'Keep this unsent message')
    assert.ok(tab() && !tab()!.hasAttribute('data-current'), 'the Settings tab stays open')

    await show()
    await click(button('Back'))
    assert.equal(page(), null)
    assert.equal(selected(), 'a', 'Back from Settings is the Session it covered')

    await show()
    await open('b')
    assert.equal(page(), null)
    assert.equal(selected(), 'b')

    await show()
    await act(() => {
      page()!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
    })
    assert.equal(page(), null)
    assert.equal(tab(), null, 'Escape closes the tab')
    assert.equal(selected(), 'b')
  } finally {
    await screen.close()
  }
})

test('resizing locks selection only for the active pointer and releases it on blur or removal', async () => {
  const screen = await mountScreen()
  const { document, act } = screen
  const window = document.defaultView!
  const handle = document.querySelector<HTMLElement>('[aria-label="Resize sidebar"]')!
  handle.setPointerCapture = () => {}
  const pointer = (type: string, pointerId = 1) =>
    handle.dispatchEvent(Object.assign(new window.MouseEvent(type, { bubbles: true }), { pointerId, isPrimary: true }))
  const selectable = () =>
    document.body.dispatchEvent(new window.Event('selectstart', { bubbles: true, cancelable: true }))
  try {
    pointer('pointerdown')
    pointer('pointerup', 2)
    assert.equal(selectable(), false)
    await act(() => {
      window.dispatchEvent(new window.Event('blur'))
    })
    assert.ok(selectable())
    pointer('pointerdown')
    pointer('pointercancel')
    assert.ok(selectable())
    pointer('pointerdown')
    await screen.click(document.querySelector('button[aria-label="Hide sidebar"]'))
    assert.equal(handle.isConnected, false)
    assert.ok(selectable())
    assert.notEqual(document.documentElement.style.userSelect, 'none')
  } finally {
    await screen.close()
  }
})

test('Select All expands a passage within its message and leaves editable fields alone', async () => {
  const screen = await mountScreen()
  const { document } = screen
  const window = document.defaultView!
  const { isMacPlatform } = await import('../src/lib/platform-keys')
  const selectAll = (target: Element, init: KeyboardEventInit = {}) =>
    target.dispatchEvent(
      new window.KeyboardEvent('keydown', {
        bubbles: true,
        cancelable: true,
        key: 'a',
        metaKey: isMacPlatform,
        ctrlKey: !isMacPlatform,
        ...init
      })
    )
  try {
    await screen.open('a')
    const field = screen.composer()
    const message = document.querySelector('[data-slot="user-message"] [data-slot="chat-markdown"]')!
    assert.ok(message?.textContent)
    const selection = document.getSelection()!
    field.blur()
    selection.collapse(message.querySelector('p')!.firstChild!, 1)
    assert.ok(selectAll(document.body, { isComposing: true }))
    assert.ok(selectAll(document.body, { altKey: true }))
    assert.equal(selectAll(document.body), false)
    assert.equal(selection.toString(), message.textContent)
    await screen.type(field, 'private draft')
    assert.ok(selectAll(field))
    assert.equal(field.value, 'private draft')
  } finally {
    await screen.close()
  }
})

test('switching computers preserves the local split, focus and both unsent drafts', async () => {
  const screen = await mountScreen(true)
  const { document, open, selected, pane, composer, type, dragRow, switchEnvironment } = screen
  try {
    await open('a')
    await type(composer(), 'Local draft A')
    await dragRow('b')
    await type(composer(pane('b')), 'Local draft B')
    assert.equal(selected(), 'b')
    await switchEnvironment(true)
    assert.ok(document.querySelector('[data-tab-id="a"]'), 'the split stays mounted')
    assert.ok(document.querySelector('[data-tab-id="b"]'), 'the other computer opens beside the local tab')
    assert.equal(composer(pane('a')).value, 'Local draft A')
    await switchEnvironment(false)
    assert.equal(composer(pane('a')).value, 'Local draft A')
    assert.equal(composer(pane('b')).value, 'Local draft B')
    assert.equal(selected(), 'b')
  } finally {
    await screen.close()
  }
})

test('search can open local work while the selected computer has no snapshot', async () => {
  const screen = await mountScreen(true)
  const { controller, document, act, shortcut, click } = screen
  try {
    controller.source.sessionSearch!.search = async ({ query }) => ({
      epoch: controller.read().snapshot!.epoch,
      sequence: 1,
      query,
      sessions: [{ sessionId: 'a', title: 'a', titleMatches: [], recentAtMs: 1 }],
      messages: []
    })
    await screen.switchEnvironment(true)
    assert.equal(document.querySelector('[data-engine-ready]')?.getAttribute('data-engine-ready'), 'false')
    await shortcut('k')
    assert.ok(document.querySelector('input[aria-label^="Search sessions"]'), 'the window still has a search reader')
    await act(() => new Promise<void>((resolve) => setTimeout(resolve, 0)))
    await click(document.querySelector<HTMLElement>('[cmdk-item]:has([data-slot="search-computer"])'))
    assert.equal(screen.selected(), 'a')
    assert.equal(screen.chosen.at(-1), undefined)
  } finally {
    await screen.close()
  }
})

test('a new local draft keeps its text and Back retains an explicitly visited offline computer draft', async () => {
  const screen = await mountScreen(true)
  try {
    screen.controller.source.sessionSearch!.search = async ({ query }) => ({
      epoch: screen.controller.read().snapshot!.epoch,
      sequence: 1,
      query,
      sessions: [{ sessionId: 'a', title: 'a', titleMatches: [], recentAtMs: 1 }],
      messages: []
    })
    await screen.typeDraft('Local work stays here')
    await screen.open('a')
    await screen.switchEnvironment(true)
    const remote = screen.document.querySelector('[data-tab-id][data-current]')?.getAttribute('data-tab-id')
    assert.match(remote ?? '', /^#remote-/)
    await screen.shortcut('k')
    await screen.act(() => new Promise<void>((resolve) => setTimeout(resolve, 0)))
    await screen.click(screen.document.querySelector<HTMLElement>('[cmdk-item]:has([data-slot="search-computer"])'))
    assert.equal(screen.selected(), 'a')
    await screen.shortcut('t')
    assert.equal(screen.draft()?.value, 'Local work stays here')
    await screen.click(screen.button('Back'))
    assert.equal(screen.selected(), 'a')
    await screen.click(screen.button('Back'))
    assert.equal(screen.document.querySelector('[data-tab-id][data-current]')?.getAttribute('data-tab-id'), remote)
    await screen.click(screen.button('Back'))
    assert.equal(screen.selected(), 'a')
  } finally {
    await screen.close()
  }
})

test('one list holds the Sessions of every connected computer and opens each on its own', async () => {
  const screen = await mountScreen(true)
  const { sessionSummary } = (await import(harnessUrl)) as {
    sessionSummary(id: string, patch: Partial<SessionSummary>): SessionSummary
  }
  const asked: string[] = []
  const computer = (name: string, online = true): RemotePeer => ({
    accountId: 'account',
    hostId: name + '-host',
    deviceId: 'device',
    grantId: name,
    label: name,
    cursor: '1',
    online,
    scopes: ['read'],
    io: async () => assert.fail('Unexpected file access'),
    async agent(call) {
      asked.push(`${name}:${call.kind}`)
      if (call.kind !== 'overview') throw new Error('offline')
      return {
        kind: 'overview',
        epoch: name,
        sequence: 1,
        projects: [],
        sessions: call.archived ? [] : [sessionSummary(name + '-session', { title: `Work on ${name}` })],
        nextOffset: null
      }
    }
  })
  const status = {
    clientId: 'device',
    label: 'Mac Air',
    connections: [],
    snapshot: {
      devices: [
        { endpointId: 'device', role: 'client', label: 'Mac Air' },
        ...['server', 'studio'].map((name) => ({
          endpointId: name + '-host',
          role: 'host',
          kind: 'desktop',
          label: name,
          online: true,
          suspended: false
        }))
      ],
      bindings: ['server', 'studio'].map((name) => ({
        clientId: 'device',
        hostId: name + '-host',
        requestId: name,
        active: true,
        scopes: ['read']
      }))
    }
  } as unknown as ClientState['status']
  const { act, open, document } = screen
  const ids = () =>
    [...document.querySelectorAll<HTMLElement>('[data-session-row-id]')].map((row) => row.dataset.sessionRowId)
  const parts = () =>
    [...document.querySelectorAll('[data-slot="device-section"]')].map((part) => part.getAttribute('aria-label'))
  try {
    const local = ids()
    assert.deepEqual(parts(), [], 'one computer needs no name in the list')
    await screen.setPeers([computer('server'), computer('studio')], status)
    await act(async () => {})
    assert.deepEqual(parts(), ['Mac Air', 'server', 'studio'])
    assert.deepEqual(ids(), [...local, 'server/server-session', 'studio/studio-session'])
    // A split shows another pane of this computer, which is still one computer.
    await open('a')
    await screen.dragRow('b')
    assert.deepEqual(parts(), ['Mac Air', 'server', 'studio'])
    assert.equal(ids().length, local.length + 2)
    await open('studio/studio-session')
    assert.deepEqual(screen.chosen, ['studio'])
    assert.equal(screen.selected(), 'studio-session')
    assert.ok(asked.includes('studio:sessionView'))
    assert.ok(!asked.includes('server:sessionView'), 'only the opened computer reads the Session')
    // The list keeps its order whichever computer is on screen.
    assert.deepEqual(parts(), ['Mac Air', 'server', 'studio'])
    // A directory outage keeps live panes and their last visible names, even when all peers go offline.
    await screen.setPeers([computer('server', false), computer('studio', false)], undefined, status?.snapshot)
    assert.deepEqual(parts(), ['Mac Air', 'server', 'studio'])
    assert.ok(ids().includes('server/server-session'))
    assert.equal(screen.selected(), 'studio-session')
    const tabComputer = document.querySelector('[data-current] [data-slot="session-tab-computer"]')
    assert.match(tabComputer?.getAttribute('title') ?? '', /^studio/)
    await screen.setPeers([computer('server'), computer('studio')], status)
    assert.deepEqual(parts(), ['Mac Air', 'server', 'studio'])
    await open('local/a')
    assert.equal(screen.chosen.at(-1), undefined)
    assert.equal(screen.selected(), 'a')
    // A computer that drops keeps what it last sent and says so.
    await screen.setPeers([computer('server', false), computer('studio')], status)
    assert.ok(ids().includes('server/server-session'))
    assert.match(document.querySelector('[data-slot="device-section"][aria-label="server"]')!.textContent!, /Offline/)
    await screen.setPeers([computer('studio')], status)
    assert.ok(!ids().includes('server/server-session'))
    await screen.setPeers([computer('studio')], undefined, status?.snapshot)
    assert.deepEqual(parts(), ['Mac Air', 'studio'], 'a cached directory cannot bring back a removed computer')
  } finally {
    await screen.close()
  }
})

test('a reference opens a readable archived session and leaves a missing target disabled', async () => {
  const { controller, open, click, document, dragRow, composer, act, close } = await mountScreen()
  try {
    await open('a')
    await dragRow('b', composer())
    await dragRow('c', composer())
    const refs = () => [
      ...document.querySelectorAll<HTMLButtonElement>(
        '[aria-label="Session references"] button:not([aria-label^="Remove"])'
      )
    ]
    const archive = controller.source.sessionArchive!
    await act(async () => {
      assert.ok((await archive.archive('b')).accepted)
    })
    await act(async () => {
      assert.ok(
        await controller.action({
          kind: 'deleteSession',
          commandId: controller.commandId(),
          sessionId: 'c',
          removeWorktree: false
        })
      )
    })
    assert.ok(!document.querySelector('[data-session-row-id="b"]'))
    assert.ok(refs().some((button) => button.disabled && button.textContent?.includes('Unavailable session')))
    const link = refs().find((button) => button.textContent === 'b')
    assert.ok(link && !link.disabled, 'an archived session can still be read')
    await click(link)
    assert.equal(controller.read().selected, 'b')
    assert.ok(controller.read().control?.summary.archive)
    assert.equal(controller.block?.kind, 'archived')
  } finally {
    await close()
  }
})
