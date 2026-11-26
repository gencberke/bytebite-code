import assert from 'node:assert/strict'
import test, { type TestContext } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'

// GEN-271, GEN-273: the still ocean scene behind New session. Rendered with the real component
// over a stand-in WebGL 2 context: a still scene costs nothing for changes it does not show, and a
// first draw that fails gives way to the fallback instead of a blank canvas.

type Stage = {
  window: JSDOM['window']
  /** Delivers a resize of the canvas, as the browser's first observation does. */
  resize(): Promise<void>
  draws: () => number
  styleReads: () => number
  sightObservers: () => number
  /** Whether a 2D context can be had for the glyph sheet. */
  setTwoD(available: boolean): void
}

async function withStage(t: TestContext, run: (stage: Stage) => Promise<void>) {
  const dom = new JSDOM('<!doctype html><html><body></body></html>', {
    url: 'http://localhost/',
    pretendToBeVisual: true
  })
  const window = dom.window
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {}
  })) as unknown as typeof window.matchMedia
  window.HTMLElement.prototype.getBoundingClientRect = function () {
    return { left: 0, top: 0, width: 300, height: 200, right: 300, bottom: 200, x: 0, y: 0 } as DOMRect
  }
  let draws = 0
  let styleReads = 0
  let sightObservers = 0
  let twoD = true
  const gl = new Proxy({} as Record<string, unknown>, {
    get(_, name) {
      if (typeof name !== 'string') return undefined
      if (/^[A-Z0-9_]+$/.test(name)) return 1
      if (name === 'getExtension') return () => ({ loseContext() {} })
      if (name === 'getAttachedShaders') return () => []
      if (name === 'drawArrays') return () => draws++
      return () => ({})
    }
  })
  const flat = {
    font: '',
    fillStyle: '',
    textBaseline: '',
    textAlign: '',
    measureText: () => ({ width: 4 }),
    fillRect() {},
    fillText() {},
    getImageData: () => ({ data: [128, 128, 128, 255] })
  }
  window.HTMLCanvasElement.prototype.getContext = function (kind: string) {
    if (kind === 'webgl2') return gl
    return kind === '2d' && twoD ? flat : null
  } as unknown as typeof window.HTMLCanvasElement.prototype.getContext
  let observed: ((entries: { target: Element }[]) => void) | undefined
  let canvasTarget: Element | undefined
  const globals: Record<string, unknown> = {
    window,
    document: window.document,
    navigator: window.navigator,
    Node: window.Node,
    Element: window.Element,
    HTMLElement: window.HTMLElement,
    HTMLCanvasElement: window.HTMLCanvasElement,
    Document: window.Document,
    DocumentFragment: window.DocumentFragment,
    MutationObserver: window.MutationObserver,
    Event: window.Event,
    getComputedStyle: (element: Element) => {
      styleReads++
      return window.getComputedStyle(element)
    },
    requestAnimationFrame: window.requestAnimationFrame.bind(window),
    cancelAnimationFrame: window.cancelAnimationFrame.bind(window),
    WebGL2RenderingContext: class {},
    Image: class {
      onload: (() => void) | null = null
      onerror: (() => void) | null = null
      set src(_: string) {
        queueMicrotask(() => this.onload?.())
      }
    },
    ResizeObserver: class {
      constructor(callback: (entries: { target: Element }[]) => void) {
        observed = callback
      }
      observe(target: Element) {
        if (target instanceof window.HTMLCanvasElement) canvasTarget = target
      }
      unobserve() {}
      disconnect() {}
    },
    IntersectionObserver: class {
      constructor() {
        sightObservers++
      }
      observe() {}
      disconnect() {}
    },
    IS_REACT_ACT_ENVIRONMENT: true
  }
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of Object.entries(globals)) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const React = await import('react')
  try {
    await run({
      window,
      resize: async () => {
        await React.act(async () => observed?.([{ target: canvasTarget! }]))
      },
      draws: () => draws,
      styleReads: () => styleReads,
      sightObservers: () => sightObservers,
      setTwoD: (available) => {
        twoD = available
      }
    })
  } finally {
    t.mock.timers.reset()
    window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
}

async function mount(props: { moving?: boolean } = {}) {
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { OceanScene } = await import('../src/components/brand/ocean-scene')
  const container = document.createElement('div')
  document.body.append(container)
  const root = createRoot(container)
  const render = async (moving: boolean) => {
    await React.act(async () =>
      root.render(<OceanScene moving={moving} fallback={<div data-slot="ocean-fallback" />} />)
    )
    // The sprite sheet loads, then the stage starts.
    await React.act(() => setImmediate())
  }
  await render(props.moving ?? false)
  return {
    container,
    render,
    unmount: () => React.act(async () => root.unmount())
  }
}

test('a still scene draws once and ignores root changes that do not touch its look', async (t) => {
  await withStage(t, async (stage) => {
    const scene = await mount()
    await stage.resize()
    assert.equal(stage.draws(), 2, 'one frame: the scene pass and the characters pass')
    assert.equal(stage.sightObservers(), 0, 'a still scene does not watch whether it is on screen')

    // Holding the sidebar's resize handle sets an inline style on the root.
    const reads = stage.styleReads()
    document.documentElement.style.userSelect = 'none'
    await new Promise((resolve) => setTimeout(resolve, 0))
    assert.equal(stage.styleReads(), reads, 'an inline root style is not read')
    assert.equal(stage.draws(), 2)

    // A theme change is read, and redraws only when the colors it gives have changed.
    document.documentElement.classList.add('dark')
    await new Promise((resolve) => setTimeout(resolve, 0))
    assert.ok(stage.styleReads() > reads, 'a theme change is read')
    assert.equal(stage.draws(), 2, 'the same colors draw nothing')

    await scene.render(true)
    assert.equal(stage.sightObservers(), 1, 'a moving scene watches whether it is on screen')
    await scene.unmount()
  })
})

test('a first draw that cannot make its glyph sheet shows the fallback', async (t) => {
  await withStage(t, async (stage) => {
    stage.setTwoD(false)
    const scene = await mount()
    assert.equal(scene.container.querySelector('[data-slot="ocean-fallback"]'), null)
    await stage.resize()
    assert.ok(scene.container.querySelector('[data-slot="ocean-fallback"]'), 'the fallback replaces the scene')
    assert.equal(scene.container.querySelector('canvas'), null)
    assert.equal(stage.draws(), 0)
    await scene.unmount()
  })
})

test('New session moves its scene at 8 frames a second, and holds it still under reduced motion', async (t) => {
  await withStage(t, async (stage) => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { NewSessionLaunch } = await import('../src/components/new-session/new-session-launch')
    document.hasFocus = () => true
    const container = document.createElement('div')
    document.body.append(container)
    const root = createRoot(container)
    const show = async () => {
      await React.act(async () =>
        root.render(<NewSessionLaunch location={{ kind: 'folder', path: '/tmp/x' }} composer={<textarea />} />)
      )
      await React.act(() => setImmediate())
    }
    const wait = (ms: number) => React.act(() => new Promise((resolve) => setTimeout(resolve, ms)))
    await show()
    await stage.resize()
    assert.equal(stage.draws(), 2, 'the first frame')
    await wait(1000)
    const frames = (stage.draws() - 2) / 2
    // A frame is a 125 ms timer and then the next display refresh: 12 a second would give 10 or more.
    assert.ok(frames >= 5 && frames <= 8, `about 8 frames a second, saw ${frames}`)

    // Reduced motion (Settings, Appearance, Motion) rests the scene on its last frame.
    await React.act(async () => document.documentElement.setAttribute('data-motion', 'reduced'))
    await wait(10)
    const rested = stage.draws()
    await wait(300)
    assert.equal(stage.draws(), rested, 'a reduced-motion scene draws nothing more')
    await React.act(async () => root.unmount())
  })
})
