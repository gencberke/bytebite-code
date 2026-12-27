import assert from 'node:assert/strict'
import test, { type TestContext } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { ComponentProps } from 'react'
import type { SceneBackdrop as SceneBackdropType } from '../src/components/brand/scene-backdrop'

// GEN-271, GEN-273: the scene behind New session. Rendered with the real component
// over a stand-in WebGL 2 context: a still scene costs nothing for changes it does not show, and a
// first draw that fails gives way to the fallback instead of a blank canvas.

type ResizeWork = {
  /** Assignments to the scene canvas's width and height, each of which replaces its drawing buffer. */
  widths: number
  heights: number
  /** Glyph sheets drawn, and uploaded. */
  sheets: number
  uploads: number
  /** Times the texture that holds one pixel a character was allocated. */
  grids: number
}

type Stage = {
  window: JSDOM['window']
  /** Delivers a resize of the scene's view, to a new CSS size if given, as the browser's first observation does. */
  resize(width?: number, height?: number): Promise<void>
  /** What resizing has cost so far. */
  work(): ResizeWork
  /** Whether the scene's font counts as loaded. */
  setFontLoaded(loaded: boolean): void
  draws: () => number
  /** Where the last pass drew in the canvas, in device pixels from its bottom left corner. */
  viewport: () => unknown[]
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
  Object.defineProperty(window.navigator, 'platform', { value: 'MacIntel' })
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {}
  })) as unknown as typeof window.matchMedia
  let box = { width: 420, height: 300 }
  window.HTMLElement.prototype.getBoundingClientRect = function () {
    const { width, height } = box
    // Text in front of the scene covers its middle, not all of it.
    if (!this.querySelector('canvas')) return new window.DOMRect(width / 4, height / 4, width / 2, height / 2)
    return { left: 0, top: 0, width, height, right: width, bottom: height, x: 0, y: 0 } as DOMRect
  }
  const work: ResizeWork = { widths: 0, heights: 0, sheets: 0, uploads: 0, grids: 0 }
  for (const [side, count] of [
    ['width', 'widths'],
    ['height', 'heights']
  ] as const) {
    const native = Object.getOwnPropertyDescriptor(window.HTMLCanvasElement.prototype, side)!
    Object.defineProperty(window.HTMLCanvasElement.prototype, side, {
      ...native,
      set(this: HTMLCanvasElement, value: number) {
        if (this.dataset.slot === 'scene-backdrop') work[count]++
        native.set!.call(this, value)
      }
    })
  }
  let fontLoaded = true
  Object.defineProperty(window.document, 'fonts', { configurable: true, value: { check: () => fontLoaded } })
  let draws = 0
  let viewport: unknown[] = []
  let styleReads = 0
  let sightObservers = 0
  let twoD = true
  const gl = new Proxy({} as Record<string, unknown>, {
    get(_, name) {
      if (typeof name !== 'string') return undefined
      if (/^[A-Z0-9_]+$/.test(name)) return 1
      if (name === 'isContextLost') return () => false
      if (name === 'getExtension') return () => ({ loseContext() {} })
      if (name === 'getAttachedShaders') return () => []
      if (name === 'drawArrays') return () => draws++
      if (name === 'viewport') return (...args: unknown[]) => void (viewport = args)
      if (name === 'texImage2D')
        return (...args: unknown[]) => {
          // The grid is allocated empty; the shapes arrive with their pixels.
          if (args.length === 9 && args.at(-1) === null) work.grids++
          else if (args.at(-1) instanceof window.HTMLCanvasElement) work.uploads++
        }
      return () => ({})
    }
  })
  const flat = {
    font: '',
    fillStyle: '',
    textBaseline: '',
    textAlign: '',
    // The renderer measures once for each sheet it draws.
    measureText: () => {
      work.sheets++
      return { width: 4 }
    },
    fillRect() {},
    fillText() {},
    getImageData: () => ({ data: [128, 128, 128, 255] })
  }
  window.HTMLCanvasElement.prototype.getContext = function (kind: string) {
    if (kind === 'webgl2') return gl
    return kind === '2d' && twoD ? flat : null
  } as unknown as typeof window.HTMLCanvasElement.prototype.getContext
  let observed: ((entries: { target: Element }[]) => void) | undefined
  let viewTarget: Element | undefined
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
    OffscreenCanvas: undefined,
    ImageBitmapRenderingContext: undefined,
    ResizeObserver: class {
      constructor(callback: (entries: { target: Element }[]) => void) {
        observed = callback
      }
      observe(target: Element) {
        if (target.matches('canvas') || target.querySelector('canvas')) viewTarget = target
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
      resize: async (width = box.width, height = box.height) => {
        box = { width, height }
        await React.act(async () => observed?.([{ target: viewTarget! }]))
      },
      work: () => ({ ...work }),
      setFontLoaded: (loaded) => {
        fontLoaded = loaded
      },
      draws: () => draws,
      viewport: () => viewport,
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

type Shown = Pick<
  ComponentProps<typeof SceneBackdropType>,
  'moving' | 'movement' | 'strength' | 'behindText' | 'quiet' | 'sides' | 'onFrame'
>

async function mount(props: Shown = {}) {
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SceneBackdrop } = await import('../src/components/brand/scene-backdrop')
  const container = document.createElement('div')
  document.body.append(container)
  const root = createRoot(container)
  const render = async (shown: Shown) => {
    await React.act(async () => root.render(<SceneBackdrop {...shown} fallback={<div data-slot="scene-fallback" />} />))
    // The stage starts after the effect.
    await React.act(() => setImmediate())
  }
  await render(props)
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

    await scene.render({ moving: true })
    assert.equal(stage.sightObservers(), 1, 'a moving scene watches whether it is on screen')
    await scene.unmount()
  })
})

test('the two sides of a conversation keep one scene and recover together after context loss', async (t) => {
  await withStage(t, async (stage) => {
    const { act } = await import('react')
    const frames: number[] = []
    const quiet = { current: document.createElement('div') }
    const scene = await mount({ quiet, sides: true, onFrame: (frame) => frames.push(frame.cols) })
    await stage.resize(1200, 600)
    const [left, right] = scene.container.querySelectorAll('canvas')
    assert.ok(left && right)
    assert.equal(left.width + right.width, 600, 'the text column has no drawing buffer')
    assert.equal(right.style.left, '900px')
    assert.deepEqual(frames, [300], 'one frame on the full grid of four-pixel cells')

    const context = (canvas: HTMLCanvasElement, event: string) =>
      act(async () => {
        canvas.dispatchEvent(new stage.window.Event(event, { cancelable: true }))
      })
    await context(right, 'webglcontextlost')
    await context(left, 'webglcontextlost')
    await stage.resize(1600, 600)
    await context(right, 'webglcontextrestored')
    assert.ok(scene.container.querySelector('[data-slot="scene-fallback"]'))
    assert.deepEqual(frames, [300], 'no half-scene while the other side is lost')
    await context(left, 'webglcontextrestored')
    assert.equal(scene.container.querySelector('[data-slot="scene-fallback"]'), null)
    assert.deepEqual(frames, [300, 400], 'the restored frame uses the new size')
    assert.equal(right.style.left, '1200px')
    await scene.unmount()
  })
})

test('each side of a conversation takes its own room when the text column leaves the middle', async (t) => {
  await withStage(t, async (stage) => {
    const quiet = { current: document.createElement('div') }
    const scene = await mount({ quiet, sides: true })
    await stage.resize(1200, 600)
    const [left, right] = scene.container.querySelectorAll('canvas')
    assert.ok(left && right)
    // Session details takes room at the end of the row; the scene keeps the whole width.
    quiet.current.getBoundingClientRect = () => new stage.window.DOMRect(100, 0, 600, 600)
    await stage.resize(1200, 600)
    assert.equal(right.style.left, '700px')
    assert.equal((stage.viewport() as number[])[2], 500, 'the right side reaches the end of the view')
    await scene.unmount()
  })
})

test('a shared conversation buffer presents both edges again after losing its context', async (t) => {
  await withStage(t, async (stage) => {
    const { act } = await import('react')
    const { window } = stage
    const canvas = window.HTMLCanvasElement.prototype
    const original = canvas.getContext
    const frames: HTMLCanvasElement[] = []
    let source: EventTarget
    class BufferCanvas extends window.EventTarget {
      constructor() {
        super()
        source = this
      }
      getContext() {
        return original.call(document.createElement('canvas'), 'webgl2')
      }
      transferToImageBitmap() {
        return {}
      }
    }
    class Display {
      constructor(readonly canvas: HTMLCanvasElement) {}
      transferFromImageBitmap() {
        frames.push(this.canvas)
      }
    }
    canvas.getContext = function (this: HTMLCanvasElement, kind: string) {
      return kind === 'bitmaprenderer' ? new Display(this) : original.call(this, kind)
    } as typeof canvas.getContext
    Object.assign(globalThis, { OffscreenCanvas: BufferCanvas, ImageBitmapRenderingContext: Display })
    const quiet = { current: document.createElement('div') }
    const scene = await mount({ quiet, sides: true })
    await stage.resize(1200, 600)
    const [left, right] = scene.container.querySelectorAll('canvas')
    assert.ok(left && right)
    assert.deepEqual(frames, [left, right])
    assert.equal(stage.work().uploads, 1, 'both edges use one glyph sheet')
    await act(async () => {
      source.dispatchEvent(new window.Event('webglcontextlost', { cancelable: true }))
    })
    await stage.resize(1600, 600)
    assert.equal(frames.length, 2)
    assert.ok(scene.container.querySelector('[data-slot="scene-fallback"]'))
    await act(async () => {
      source.dispatchEvent(new window.Event('webglcontextrestored'))
    })
    assert.deepEqual(frames, [left, right, left, right])
    assert.equal(left.width + right.width, 800)
    assert.equal(right.style.left, '1200px')
    assert.equal(scene.container.querySelector('[data-slot="scene-fallback"]'), null)
    await scene.unmount()
  })
})

test('a first draw that cannot make its glyph sheet shows the fallback', async (t) => {
  await withStage(t, async (stage) => {
    stage.setTwoD(false)
    const scene = await mount()
    assert.equal(scene.container.querySelector('[data-slot="scene-fallback"]'), null)
    await stage.resize()
    assert.ok(scene.container.querySelector('[data-slot="scene-fallback"]'), 'the fallback replaces the scene')
    assert.equal(scene.container.querySelector('canvas'), null)
    assert.equal(stage.draws(), 0)
    await scene.unmount()
  })
})

test('a resize replaces only what the new size, font or pixel ratio changes', async (t) => {
  await withStage(t, async (stage) => {
    stage.setFontLoaded(false)
    const scene = await mount()
    /** The work one step does, checking that it also draws one frame. */
    const step = async (act: () => Promise<void>) => {
      const before = stage.work()
      const draws = stage.draws()
      await act()
      assert.equal(stage.draws(), draws + 2, 'the step draws the scene once')
      const after = stage.work()
      return {
        widths: after.widths - before.widths,
        heights: after.heights - before.heights,
        sheets: after.sheets - before.sheets,
        uploads: after.uploads - before.uploads,
        grids: after.grids - before.grids
      }
    }
    const none = { widths: 0, heights: 0, sheets: 0, uploads: 0, grids: 0 }
    const sheet = { sheets: 1, uploads: 1 }

    await stage.resize()
    const canvas = scene.container.querySelector('canvas')!
    // Characters are 4 by 7 pixels here, so 418 and 420 pixels are both 105 columns; the canvas
    // starts at the exact size, with no over-allocation for a window that never resizes.
    assert.deepEqual([canvas.width, canvas.height], [420, 300])
    assert.deepEqual(await step(() => stage.resize(418, 300)), none, 'a small step of a drag allocates nothing')
    assert.deepEqual(await step(() => stage.resize(250, 300)), { ...none, widths: 1, grids: 1 }, 'the sidebar opens')
    assert.deepEqual(await step(() => stage.resize(250, 100)), { ...none, heights: 1, grids: 1 }, 'only the height')

    // The larger canvas keeps one pixel to a device pixel and the view is its top left corner.
    assert.deepEqual([canvas.width, canvas.height], [314, 164])
    assert.deepEqual([canvas.style.width, canvas.style.height], ['314px', '164px'])
    assert.deepEqual(stage.viewport(), [0, 64, 250, 100])

    stage.setFontLoaded(true)
    assert.deepEqual(await step(() => stage.resize(249, 100)), { ...none, ...sheet }, 'the font has loaded')

    canvas.style.fontFamily = 'Menlo'
    assert.deepEqual(await step(() => stage.resize()), { ...none, ...sheet }, 'another font')

    // The same device pixels at twice the ratio: larger characters, so fewer rows of them.
    await stage.resize(248, 100)
    Object.defineProperty(stage.window, 'devicePixelRatio', { configurable: true, value: 2 })
    assert.deepEqual(await step(() => stage.resize(124, 50)), { ...none, ...sheet, grids: 1 }, 'another pixel ratio')
    assert.deepEqual([canvas.style.width, canvas.style.height], ['157px', '82px'])

    // A restored context builds its textures again and starts at the current exact size.
    const { act } = await import('react')
    const restore = () =>
      act(async () => {
        canvas.dispatchEvent(new stage.window.Event('webglcontextlost', { cancelable: true }))
        canvas.dispatchEvent(new stage.window.Event('webglcontextrestored'))
      })
    assert.deepEqual(await step(restore), { ...sheet, widths: 1, heights: 1, grids: 1 }, 'a restored context')

    // A sheet that cannot be drawn leaves the canvas as it was and gives way to the fallback.
    const before = stage.work()
    stage.setTwoD(false)
    canvas.style.fontFamily = 'Consolas'
    await stage.resize(200, 100)
    assert.deepEqual(stage.work(), before)
    assert.ok(scene.container.querySelector('[data-slot="scene-fallback"]'), 'the fallback replaces the scene')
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

test('the scene keeps its chosen pace, and a still one draws once', async (t) => {
  await withStage(t, async (stage) => {
    document.hasFocus = () => true
    const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))
    const times: number[] = []
    const scene = await mount({ moving: true, movement: 'still', onFrame: (frame) => times.push(frame.time) })
    await stage.resize()
    await wait(400)
    assert.equal(times.length, 1, 'a still scene rests on its first frame')

    /** Scene seconds each frame advances, once moving. */
    const step = async (movement: 'slow' | 'lively') => {
      times.length = 0
      await scene.render({ moving: true, movement, onFrame: (frame) => times.push(frame.time) })
      await wait(900)
      assert.ok(times.length >= 4, `${movement} moves`)
      return (times.at(-1)! - times[1]!) / (times.length - 2)
    }
    const slow = await step('slow')
    const lively = await step('lively')
    assert.ok(lively > slow * 2, `lively (${lively}) runs well ahead of slow (${slow})`)

    // A change of strength redraws a resting scene once and leaves its moment alone.
    await scene.render({ movement: 'still', onFrame: (frame) => times.push(frame.time) })
    const rested = stage.draws()
    const at = times.at(-1)
    await scene.render({ movement: 'still', strength: 'bold', onFrame: (frame) => times.push(frame.time) })
    assert.equal(stage.draws(), rested + 2)
    assert.equal(times.at(-1), at)
    await scene.unmount()
  })
})

test('New session without a scene is plain: no canvas and no stand-in', async (t) => {
  await withStage(t, async () => {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { NewSessionLaunch } = await import('../src/components/new-session/new-session-launch')
    const container = document.createElement('div')
    const root = createRoot(container)
    await React.act(async () =>
      root.render(
        <NewSessionLaunch scene="none" location={{ kind: 'folder', path: '/tmp/x' }} composer={<textarea />} />
      )
    )
    assert.ok(container.querySelector('textarea'))
    assert.equal(container.querySelector('canvas, .new-session-glow, .h-40 > *'), null)
    await React.act(async () => root.unmount())
  })
})

test('a scene whose text leaves it no room rests until there is some', async (t) => {
  await withStage(t, async (stage) => {
    document.hasFocus = () => true
    const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))
    const column = document.createElement('div')
    column.getBoundingClientRect = () => new stage.window.DOMRect(20, -600, 736, 1800)
    const scene = await mount({ moving: true, quiet: { current: column } })
    await stage.resize(776, 600)
    const first = stage.draws()
    await wait(400)
    assert.equal(stage.draws(), first, 'a narrow conversation draws no frames nobody can see')

    await stage.resize(1600, 600)
    const widened = stage.draws()
    await wait(400)
    assert.ok(stage.draws() > widened, 'room beside the text sets it moving')

    await stage.resize(776, 600)
    await scene.render({ moving: true, quiet: { current: column }, behindText: 'faded' })
    const kept = stage.draws()
    await wait(400)
    assert.ok(stage.draws() > kept, 'a scene kept behind the text needs no room beside it')
    await scene.unmount()
  })
})
