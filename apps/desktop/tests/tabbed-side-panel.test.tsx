import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

test('the Session panel loads counts, activates Changes, reorders tabs and restores keyboard focus', async () => {
  const { window } = new JSDOM('<div id="root"></div>', { url: 'http://localhost', pretendToBeVisual: true })
  const { document } = window
  Object.defineProperty(window.navigator, 'platform', { value: 'MacIntel' })
  const scrolled: string[] = []
  window.HTMLElement.prototype.scrollIntoView = function () {
    const id = this.querySelector<HTMLElement>('[data-panel-tab]')?.dataset.panelTab ?? this.dataset.panelTab
    if (id) scrolled.push(id)
  }
  window.HTMLElement.prototype.scrollTo = () => {}
  const resizeObservers = new Map<Element, () => void>()
  class ResizeObserverStub {
    constructor(private callback: () => void) {}
    observe(target: Element) {
      resizeObservers.set(target, this.callback)
    }
    disconnect() {}
  }
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {}
  })) as unknown as typeof window.matchMedia
  const globals = Object.entries({
    window,
    document,
    navigator: window.navigator,
    HTMLElement: window.HTMLElement,
    Element: window.Element,
    Node: window.Node,
    NodeFilter: window.NodeFilter,
    DOMRect: window.DOMRect,
    CustomEvent: window.CustomEvent,
    MutationObserver: window.MutationObserver,
    customElements: window.customElements,
    getComputedStyle: window.getComputedStyle.bind(window),
    requestAnimationFrame: window.requestAnimationFrame.bind(window),
    cancelAnimationFrame: window.cancelAnimationFrame.bind(window),
    ResizeObserver: ResizeObserverStub,
    IS_REACT_ACT_ENVIRONMENT: true
  })
  const saved = globals.map(([name]) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const)
  for (const [name, value] of globals) Object.defineProperty(globalThis, name, { configurable: true, value })

  const React = await import('react')
  const { act } = React
  const { createRoot } = await import('react-dom/client')
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
  const { ScriptedEngine, openRealController, settle } = await import(harnessUrl)
  const engine = new ScriptedEngine()
  engine.addSession('a')
  engine.addSession('b')
  engine.handlers.set(
    'read_workspace_changes',
    ({ sessionId, countsOnly }: { sessionId?: string; countsOnly?: boolean }) => ({
      epoch: engine.snapshot.epoch,
      sessionId,
      workspace: '/workspace',
      data: {
        kind: 'ready',
        truncated: false,
        files: [
          {
            path: countsOnly ? 'summary.md' : 'details.md',
            layer: 'unstaged',
            change: 'modified',
            availability: 'ready',
            patch: null,
            message: null,
            additions: 4,
            deletions: 2
          }
        ]
      }
    })
  )
  const app = await openRealController(engine)
  const root = createRoot(document.getElementById('root')!)
  const maybe = (selector: string) => document.querySelector<HTMLButtonElement>(selector)
  const find = (selector: string) => {
    const item = maybe(selector)
    assert.ok(item, selector)
    return item
  }
  const button = (label: string) => find(`button[aria-label="${label}"]`)
  const tab = (id: string) => find(`button[data-panel-tab="${id}"]`)
  const order = () =>
    [...document.querySelectorAll<HTMLElement>('button[data-panel-tab]')].map((tab) => tab.dataset.panelTab)
  const active = () => maybe('button[data-panel-tab][aria-current]')?.dataset.panelTab
  const nextFrame = () => new Promise<void>((resolve) => window.requestAnimationFrame(() => resolve()))
  const interact = async (action: () => void) => {
    await act(async () => {
      action()
      await settle()
    })
    await act(nextFrame)
  }
  const click = (element: HTMLElement, detail = 1) =>
    interact(() => element.dispatchEvent(new window.MouseEvent('click', { bubbles: true, detail })))
  const key = (target: EventTarget, key: string, options?: KeyboardEventInit) =>
    interact(() =>
      target.dispatchEvent(new window.KeyboardEvent('keydown', { bubbles: true, cancelable: true, key, ...options }))
    )
  const shortcut = () => key(window, 'D', { metaKey: true, shiftKey: true })
  try {
    await act(async () => {
      await app.controller.select('a')
      root.render(
        <TooltipProvider>
          <SessionScreen controller={app.controller} />
        </TooltipProvider>
      )
      await settle()
    })
    assert.equal(active(), undefined, 'first visit starts closed')
    await click(button('Show side panel'))
    const page = find('[data-slot="panel-open-page"]')
    assert.equal(page.querySelectorAll('button').length, 1)
    assert.match(page.textContent ?? '', /Changes.*1 file.*4 added, 2 removed/)
    assert.equal(
      engine.calls.find(({ name }: { name: string }) => name === 'read_workspace_changes')?.args.countsOnly,
      true
    )
    await key(window, 'd')
    await key(window, 'f')
    assert.equal(active(), 'new')
    const tile = find('[data-slot="panel-open-page"] button')
    await interact(() => tile.focus())
    await click(tile, 0)
    assert.equal(document.activeElement, tab('changes'))
    assert.deepEqual(order(), ['changes'])
    assert.equal(tab('changes').getAttribute('aria-label'), 'Changes, 1 file')
    assert.match(find('[data-slot="changes-panel"]').textContent ?? '', /details\.md/)
    assert.equal(button('Refresh changes').disabled, false)
    assert.equal(button('Refresh changes').closest('[data-slot="changes-panel"]'), null)
    assert.equal(
      engine.calls.filter(({ name }: { name: string }) => name === 'read_workspace_changes').at(-1)?.args.countsOnly,
      false
    )

    await click(button('New tab'))
    const nav = find('nav[aria-label="Side panel tabs"]')
    Object.defineProperties(nav, { clientWidth: { value: 50 }, scrollWidth: { value: 200 } })
    await interact(() => resizeObservers.get(nav)?.())
    assert.ok(nav.classList.contains('mask-r-from-90%'))
    assert.equal(button('New tab').parentElement, nav.parentElement, 'the New button stays outside the overflow')
    assert.ok(scrolled.includes('new'))

    const transfer = { effectAllowed: '', dropEffect: '', setData() {} }
    const drag = (target: HTMLElement, type: string) => {
      const event = new window.Event(type, { bubbles: true, cancelable: true })
      Object.defineProperty(event, 'dataTransfer', { value: transfer })
      target.dispatchEvent(event)
    }
    await interact(() => {
      drag(tab('changes'), 'dragstart')
      drag(tab('new'), 'dragover')
      drag(tab('new'), 'drop')
    })
    assert.deepEqual(order(), ['new', 'changes'])
    assert.equal(active(), 'new')

    await interact(() => tab('changes').focus())
    await key(tab('changes'), 'ArrowLeft', { altKey: true, shiftKey: true })
    assert.deepEqual(order(), ['changes', 'new'])
    assert.equal(document.activeElement, tab('changes'))
    await key(tab('changes'), 'ArrowRight', { altKey: true, shiftKey: true })
    assert.deepEqual(order(), ['new', 'changes'])
    assert.equal(document.activeElement, tab('changes'))
    assert.equal(active(), 'new')

    const menu = async (id: string, title: string) => {
      await interact(() =>
        tab(id).dispatchEvent(new window.MouseEvent('contextmenu', { bubbles: true, cancelable: true }))
      )
      const entry = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(
        (item) => item.textContent === title
      )
      assert.ok(entry, title)
      await interact(() => entry.focus())
      await key(entry, 'Enter')
    }
    await menu('changes', 'Move left')
    assert.deepEqual(order(), ['changes', 'new'])
    assert.equal(document.activeElement, tab('changes'))
    await menu('changes', 'Move right')
    assert.deepEqual(order(), ['new', 'changes'])
    assert.equal(document.activeElement, tab('changes'))

    await shortcut()
    assert.equal(active(), 'changes')
    await shortcut()
    assert.equal(document.activeElement, button('Show side panel'))
    assert.equal(active(), undefined)
    await shortcut()
    assert.equal(active(), 'changes')

    await click(button('Close Changes'), 0)
    assert.equal(active(), 'new')
    assert.equal(document.activeElement, tab('new'))
    await menu('new', 'Close')
    assert.equal(document.activeElement, button('Show side panel'))
    await click(button('Show side panel'))
    await click(find('[data-slot="panel-open-page"] button'))
    await click(button('New tab'))
    await click(find('[data-slot="panel-open-page"] button'))
    assert.deepEqual(order(), ['changes'], 'choosing the Changes tile focuses the existing tab and consumes New')
    await interact(() => tab('changes').dispatchEvent(new window.MouseEvent('auxclick', { bubbles: true, button: 1 })))
    assert.deepEqual(order(), ['new'])

    await act(async () => {
      await app.controller.select('b')
      await settle()
    })
    assert.equal(active(), undefined)
    await click(button('Show side panel'))
    await click(find('[data-slot="panel-open-page"] button'))
    await act(async () => {
      await app.controller.select('a')
      await settle()
    })
    assert.equal(active(), 'new')
    await act(async () => {
      await app.controller.select('b')
      await settle()
    })
    assert.equal(active(), 'changes')
  } finally {
    await act(async () => root.unmount())
    app.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
