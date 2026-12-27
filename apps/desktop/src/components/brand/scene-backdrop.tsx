// A scene drawn in characters behind a surface: the ocean (D-68), or another one chosen in Appearance.
import { useEffect, useRef, useState, type ReactNode, type RefObject } from 'react'
import { cn } from '@/lib/class-names'
import { motionReduced } from '@/lib/motion-preference'
import { isMacPlatform } from '@/lib/platform-keys'
import type { Scene } from './scene-definition'
import { isPainted, pictureOf, type AnyScene } from './scene-picture'
import { createSceneRenderer, sceneEdges, type SceneLook } from './scene-renderer'
import { sceneOf, type SceneId } from './scenes'

/** What one drawn frame cost, for the prototype's readout. */
export type SceneFrame = {
  cols: number
  rows: number
  /** Milliseconds of script the frame took: placing the figures and issuing the two draws. */
  scriptMs: number
  /** Frames drawn since the scene started, and seconds of scene time. */
  frames: number
  time: number
}

export type SceneMovement = 'still' | 'slow' | 'normal' | 'lively'
export type SceneStrength = 'subtle' | 'standard' | 'bold'
export type SceneBehindText = 'clear' | 'faded' | 'visible'

/** Seconds of scene time for each second it moves. */
const PACE: Record<SceneMovement, number> = { still: 0, slow: 0.5, normal: 1, lively: 1.75 }

/** The share of the standard ink the scene is drawn with. */
const INK: Record<SceneStrength, number> = { subtle: 0.55, standard: 1, bold: 1.5 }

/** The share of the scene's ink that stays behind the text in front of it. */
const KEPT: Record<SceneBehindText, number> = { clear: 0, faded: 0.3, visible: 0.6 }

/** Whether any of the scene shows behind text, so a conversation needs more than its two sides. */
export const behindTextShown = (behindText: SceneBehindText = 'clear') => KEPT[behindText] > 0

type SceneBackdropProps = {
  /** One of the app's scenes, or one read from the user's file. */
  scene?: SceneId | Scene
  /** Whether the scene moves. A still scene is drawn once and again only when it must be. */
  moving?: boolean
  /** How fast it moves while it does; a still one never does. */
  movement?: SceneMovement
  strength?: SceneStrength
  /** How much of it stays drawn behind `quiet`. */
  behindText?: SceneBehindText
  /** Scales the characters and the quiet margin, for a small picture of a larger window. */
  zoom?: number
  /**
   * Frames a second while moving. Characters change in steps, so a low rate reads as intended; 8
   * is the owner's choice from the release measurement (GEN-271, step 3).
   */
  framesPerSecond?: number
  /**
   * Moves whatever the Motion setting and the window's focus are. Only for looking at the
   * prototype and measuring it: the app never sets it.
   */
  always?: boolean
  /**
   * What the scene keeps quiet around, such as a greeting and its composer: wherever it is laid
   * out over the canvas and however large it grows.
   */
  quiet?: RefObject<HTMLElement | null>
  /** A conversation leaves only the strips beside its full-height text column visible. */
  sides?: boolean
  /** Which of the scene's composed moments to show. Without it, each visit picks one. */
  moment?: number
  onFrame?: (frame: SceneFrame) => void
  /** Shown instead where WebGL 2 is unavailable or its context cannot be restored. */
  fallback?: ReactNode
  /** Told when `fallback` shows or hides, so a surface can restore what the scene replaced. */
  onFallbackChange?: (showing: boolean) => void
  className?: string
}

/** The font size of the scene's characters, in CSS pixels: the `ascii-art` hero size. */
export const FONT_SIZE = 6

/** How far past the quiet element the quiet reaches on every side, in CSS pixels. */
const QUIET_MARGIN = 52

/** A CSS color as red, green and blue from 0 to 1, whatever notation the theme uses. */
function channels(color: string): [number, number, number] {
  const probe = document.createElement('canvas')
  probe.width = 1
  probe.height = 1
  const context = probe.getContext('2d', { willReadFrequently: true })
  if (!context) return [0.5, 0.5, 0.5]
  context.fillStyle = color
  context.fillRect(0, 0, 1, 1)
  const [red = 128, green = 128, blue = 128] = context.getImageData(0, 0, 1, 1).data
  return [red / 255, green / 255, blue / 255]
}

/** The figures take the text color; the field takes `--ocean-water`, the scenes' own. */
export function lookOf(canvas: HTMLCanvasElement): SceneLook {
  const style = getComputedStyle(canvas)
  const ink = channels(style.color)
  const lightInk = 0.2126 * ink[0] + 0.7152 * ink[1] + 0.0722 * ink[2] > 0.5
  return {
    ink,
    field: channels(style.getPropertyValue('--ocean-water')),
    // On white, saturated blue reads louder than gray ink, so the field steps back further.
    fieldStrength: lightInk ? 0.5 : 0.4,
    inkStrength: lightInk ? 0.38 : 0.5
  }
}

type SceneSettings = {
  moving: boolean
  pace: number
  ink: number
  kept: number
  zoom: number
  framesPerSecond: number
  always: boolean
  quiet: RefObject<HTMLElement | null> | undefined
  /** Seconds of scene time the scene shows when it starts or its moment changes. */
  start: number
}

/** The scene's life across its canvases: made once, then told when its settings change. */
type SceneStage = { update(settings: SceneSettings): void; dispose(): void }

/** What the stage tells its surface: the context is lost for now, back, or gone for good. */
type SceneState = 'lost' | 'drawn' | 'unavailable'

/**
 * Draws the scene on `canvas`, seen through `view`, the box that clips it, and keeps it fitted,
 * inked and moving as `settings` and the page allow. Returns nothing where WebGL 2 is unavailable;
 * tells `changed` when a lost context leaves the canvas blank, when a redraw brings it back, and
 * when it cannot be set up again. Draws only when something it shows has changed: a still scene
 * draws once.
 */
function startScene(
  view: HTMLElement,
  canvas: HTMLCanvasElement,
  right: HTMLCanvasElement | null,
  scene: AnyScene,
  initial: SceneSettings,
  listener: () => ((frame: SceneFrame) => void) | undefined,
  changed: (state: SceneState) => void
): SceneStage | undefined {
  const edges = right && isMacPlatform ? sceneEdges(canvas, right) : undefined
  // A shader that fails to build is unavailable too.
  const setUp = (target: HTMLCanvasElement) => {
    try {
      return createSceneRenderer(target, scene, edges)
    } catch {
      return undefined
    }
  }
  // One clock and one cast for both edges. A lost context pauses the whole scene.
  const primary = { target: canvas, source: edges?.buffer ?? canvas, renderer: setUp(canvas) }
  const surfaces = right && !edges ? [primary, { target: right, source: right, renderer: setUp(right) }] : [primary]
  const release = () => {
    for (const surface of surfaces) {
      surface.renderer?.dispose()
      surface.renderer = undefined
    }
  }
  const ready = () => surfaces.every((surface) => surface.renderer !== undefined)
  if (!ready()) {
    release()
    return undefined
  }
  // A draw that fails, as when no 2D context is left for the glyph sheet, gives way to the
  // fallback rather than leaving a blank canvas; the surface then disposes the stage.
  const safely = (work: () => void) => {
    try {
      work()
    } catch {
      halt()
      release()
      changed('unavailable')
    }
  }

  let settings = initial
  const pictureAt = pictureOf(scene)
  const { characters, ink: weight } = isPainted(scene) ? scene : { characters: FONT_SIZE, ink: 1 }
  let grid = { cols: 0, rows: 0, aspect: 1 }
  let scale = 1
  let time = settings.start
  let frames = 0
  let last = 0
  let timer = 0
  let request = 0
  let onScreen = true
  let showingLost = false
  // Whether the quiet zone leaves no room for the scene, as in a narrow conversation.
  let crowded = false
  // What the last draw used, so a repeated resize, quiet box or theme mutation draws nothing.
  let fitted = ''
  let calmed = ''
  let inked = ''
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)')

  const draw = () => {
    if (!ready()) return
    const started = performance.now()
    const picture = pictureAt(time, grid)
    for (const surface of surfaces) surface.renderer?.draw(time, picture)
    frames++
    if (showingLost) {
      showingLost = false
      changed('drawn')
    }
    listener()?.({ ...grid, scriptMs: performance.now() - started, frames, time })
  }
  // The quiet zone follows the element over the canvas, in shares of the canvas for its middle and
  // device pixels for its half sizes.
  // Returns whether the zone moved.
  const placeCalm = () => {
    const element = settings.quiet?.current
    if (!ready()) return false
    const box = view.getBoundingClientRect()
    const around = element?.getBoundingClientRect()
    if (box.width < 1 || box.height < 1) return false
    const margin = QUIET_MARGIN * settings.zoom
    const filled =
      around !== undefined &&
      settings.kept === 0 &&
      around.left - margin <= box.left &&
      around.right + margin >= box.right &&
      around.top - margin <= box.top &&
      around.bottom + margin >= box.bottom
    if (filled !== crowded) {
      crowded = filled
      sync()
    }
    const calm = around && {
      x: (around.left + around.width / 2 - box.left) / box.width,
      y: (around.top + around.height / 2 - box.top) / box.height,
      width: (around.width / 2 + margin) * scale,
      height: (around.height / 2 + margin) * scale,
      kept: settings.kept
    }
    const key = calm ? `${calm.x.toFixed(4)} ${calm.y.toFixed(4)} ${calm.width} ${calm.height} ${calm.kept}` : 'none'
    if (key === calmed) return false
    calmed = key
    for (const surface of surfaces) surface.renderer?.setCalm(calm)
    if (primary.renderer) grid = primary.renderer.grid()
    return true
  }
  // The colors come from the theme; channels are read again only when the theme's strings change.
  const ink = () => {
    if (!ready()) return false
    const style = getComputedStyle(canvas)
    const key = `${style.color} ${style.getPropertyValue('--ocean-water')} ${settings.ink}`
    if (key === inked) return false
    inked = key
    const look = lookOf(canvas)
    const colors = {
      ...look,
      fieldStrength: Math.min(1, look.fieldStrength * settings.ink * weight),
      inkStrength: Math.min(1, look.inkStrength * settings.ink * weight)
    }
    for (const surface of surfaces) surface.renderer?.setLook(colors)
    return true
  }
  // Sized in whole device pixels, so every character lands on the pixel grid and stays sharp. The
  // exact device box is used where the browser gives one that agrees with the pixel ratio; an
  // emulated ratio, as in a capture, leaves it at the screen's own.
  const fit = (entry?: ResizeObserverEntry) => {
    if (!primary.renderer || !ready()) return
    scale = window.devicePixelRatio || 1
    const box = view.getBoundingClientRect()
    let width = Math.round(box.width * scale)
    let height = Math.round(box.height * scale)
    const exact = entry?.devicePixelContentBoxSize?.[0]
    if (exact && Math.abs(exact.inlineSize - width) <= 1 && Math.abs(exact.blockSize - height) <= 1) {
      width = exact.inlineSize
      height = exact.blockSize
    }
    if (width < 1 || height < 1) return
    const font = getComputedStyle(canvas).fontFamily
    const column = right && settings.quiet?.current?.getBoundingClientRect()
    // Both strips use the full grid and meet the text column on a device pixel. The column leaves
    // the middle while Session details takes room beside it, so each side has its own width.
    const strip = (space: number) => Math.min(width, Math.max(1, Math.round(space * scale)))
    const edge = column ? strip(column.left - box.left) : width
    const rightEdge = column ? strip(box.left + box.width - column.left - column.width) : width
    const key = `${width} ${height} ${scale} ${font} ${edge} ${rightEdge} ${settings.zoom}`
    const sizeChanged = key !== fitted
    if (sizeChanged) {
      fitted = key
      for (const { target, renderer } of surfaces) {
        const strip =
          target === right
            ? { x: width - rightEdge, width: rightEdge }
            : { x: 0, width: edge, right: right ? rightEdge : undefined }
        renderer?.resize(width, height, font, characters * scale * settings.zoom, strip)
      }
      for (const target of right ? [canvas, right] : [canvas]) {
        // The canvas may be larger than its strip; one pixel stays one device pixel.
        target.style.width = `${target.width / scale}px`
        target.style.height = `${target.height / scale}px`
        if (target === right) target.style.left = `${(width - rightEdge) / scale}px`
      }
      grid = primary.renderer.grid()
      calmed = ''
    }
    const calmMoved = placeCalm()
    const recolored = ink()
    if (sizeChanged || calmMoved || recolored || showingLost || !frames) draw()
  }
  // Movement is the only thing the window's focus and visibility, the canvas being on screen and
  // the reduced-motion setting decide, so a still scene listens to none of them.
  let seen: IntersectionObserver | undefined
  let listening = false
  const listen = (on: boolean) => {
    if (on === listening) return
    listening = on
    if (on) {
      document.addEventListener('visibilitychange', sync)
      window.addEventListener('focus', sync)
      window.addEventListener('blur', sync)
      reduced.addEventListener('change', sync)
      if (typeof IntersectionObserver !== 'undefined') {
        seen = new IntersectionObserver(([entry]) => {
          onScreen = entry?.isIntersecting ?? true
          sync()
        })
        seen.observe(view)
      }
    } else {
      document.removeEventListener('visibilitychange', sync)
      window.removeEventListener('focus', sync)
      window.removeEventListener('blur', sync)
      reduced.removeEventListener('change', sync)
      seen?.disconnect()
      seen = undefined
      onScreen = true
    }
  }

  const shouldMove = () =>
    ready() &&
    settings.moving &&
    !crowded &&
    !document.hidden &&
    onScreen &&
    (settings.always || (!motionReduced() && document.hasFocus()))
  const halt = () => {
    window.clearTimeout(timer)
    cancelAnimationFrame(request)
    timer = 0
    request = 0
    last = 0
  }
  // One wake for each frame: a timer at the frame rate, then the next display refresh.
  const next = () => {
    timer = window.setTimeout(() => {
      request = requestAnimationFrame((now) => {
        // Scene time advances only while the scene moves, and never jumps after a pause.
        if (last) time += Math.min((now - last) / 1000, 0.25) * settings.pace
        last = now
        safely(draw)
        if (shouldMove()) next()
        else halt()
      })
    }, 1000 / settings.framesPerSecond)
  }
  const sync = () => {
    listen(ready() && settings.moving)
    if (shouldMove()) {
      if (!timer && !request) next()
    } else halt()
  }

  // One observer for the view and the quiet element, so a resize that moves both draws once.
  const resized = new ResizeObserver((entries) => {
    const own = entries.find((entry) => entry.target === view)
    safely(() => {
      if (own || right) fit(own)
      else if (placeCalm()) draw()
    })
  })
  try {
    resized.observe(view, { box: 'device-pixel-content-box' })
  } catch {
    // WebKit has no device-pixel box; the CSS box rounded to device pixels stands in.
    resized.observe(view)
  }
  let observed = settings.quiet?.current ?? undefined
  // The element can move without changing size, as when the room it is centered in narrows.
  const observe = (element: HTMLElement) => {
    resized.observe(element)
    if (element.parentElement) resized.observe(element.parentElement)
  }
  if (observed) observe(observed)
  // The system may take the GPU context back, as when it runs short of graphics memory; the scene
  // waits for it and sets itself up again, or gives way to the fallback.
  const lost = (event: Event) => {
    event.preventDefault()
    halt()
    for (const surface of surfaces) if (surface.source === event.target) surface.renderer = undefined
    showingLost = true
    changed('lost')
  }
  const restored = (event: Event) => {
    for (const surface of surfaces) {
      if (surface.source !== event.target) continue
      surface.renderer = setUp(surface.target)
      if (!surface.renderer) return changed('unavailable')
    }
    if (!ready()) return
    fitted = ''
    calmed = ''
    inked = ''
    safely(fit)
    sync()
  }
  for (const { source } of surfaces) {
    source.addEventListener('webglcontextlost', lost)
    source.addEventListener('webglcontextrestored', restored)
  }
  // A move to a display of another density changes the pixels but not the CSS box.
  let resolution = window.matchMedia(`(resolution: ${scale}dppx)`)
  const resolutionChanged = () => {
    resolution.removeEventListener('change', resolutionChanged)
    safely(fit)
    resolution = window.matchMedia(`(resolution: ${scale}dppx)`)
    resolution.addEventListener('change', resolutionChanged)
  }
  resolution.addEventListener('change', resolutionChanged)
  // The appearance changes the colors the scene is inked in and the font its characters take; the
  // Motion setting whether it moves. Nothing else on the root, such as an inline style a resize
  // handle sets while it is held, reaches the scene.
  const themed = new MutationObserver((records) => {
    if (records.some((record) => record.attributeName !== 'data-motion')) safely(fit)
    sync()
  })
  themed.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ['class', 'data-theme', 'data-font', 'data-motion']
  })

  // The resize observer's first delivery fits and draws the scene.
  sync()

  return {
    update(next) {
      const previous = settings
      settings = next
      let redraw = false
      const element = next.quiet?.current ?? undefined
      if (element !== observed) {
        if (observed) {
          resized.unobserve(observed)
          if (observed.parentElement) resized.unobserve(observed.parentElement)
        }
        if (element) observe(element)
        observed = element
        redraw = placeCalm() || redraw
      }
      if (next.start !== previous.start) {
        time = next.start
        redraw = true
      }
      if (next.kept !== previous.kept) redraw = placeCalm() || redraw
      if (next.ink !== previous.ink) redraw = ink() || redraw
      // A new rate takes effect from the next frame.
      if (next.framesPerSecond !== previous.framesPerSecond) halt()
      if (next.zoom !== previous.zoom && frames > 0) safely(fit)
      else if (redraw && frames > 0) safely(draw)
      sync()
    },
    dispose() {
      halt()
      resized.disconnect()
      resolution.removeEventListener('change', resolutionChanged)
      listen(false)
      themed.disconnect()
      for (const { source } of surfaces) {
        source.removeEventListener('webglcontextlost', lost)
        source.removeEventListener('webglcontextrestored', restored)
      }
      release()
    }
  }
}

/**
 * The scene fills its box. It is decoration: assistive technology skips it and it
 * takes no pointer. It moves only while it is asked to, motion is not reduced (Settings,
 * Appearance, Motion; System follows the system's setting), the window is visible and focused,
 * and the view is on screen. Otherwise it rests on its last frame. A change in movement or
 * strength updates the scene in place. Where WebGL 2 is missing,
 * or the system takes its context and cannot give it back, `fallback` shows instead.
 */
export function SceneBackdrop({ scene: chosen = 'ocean', ...props }: SceneBackdropProps) {
  const scene = typeof chosen === 'string' ? sceneOf(chosen) : chosen
  // Changing the scene or its canvas layout needs fresh WebGL contexts.
  return <SceneCanvas key={`${keyOf(scene)}-${!!props.sides}`} {...props} scene={scene} />
}

const keys = new WeakMap<AnyScene, number>()
let lastKey = 0

/** A key that stays with the scene for as long as it is the same object. */
function keyOf(scene: AnyScene) {
  const key = keys.get(scene) ?? ++lastKey
  keys.set(scene, key)
  return key
}

function SceneCanvas({
  scene,
  moving: wanted = false,
  movement = 'normal',
  strength = 'standard',
  behindText = 'clear',
  zoom = 1,
  framesPerSecond = 8,
  always = false,
  quiet,
  sides,
  moment,
  onFrame,
  fallback,
  onFallbackChange,
  className
}: Omit<SceneBackdropProps, 'scene'> & { scene: AnyScene }) {
  const viewRef = useRef<HTMLDivElement>(null)
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const rightRef = useRef<HTMLCanvasElement>(null)
  const onFrameRef = useRef(onFrame)
  onFrameRef.current = onFrame
  const [visit] = useState(() => Math.floor(Math.random() * scene.moments.length))
  const start = scene.moments[(moment ?? visit) % scene.moments.length] ?? 0
  // A page without WebGL 2 or resize observation shows the fallback from the start.
  const [state, setState] = useState<SceneState>(() =>
    typeof WebGL2RenderingContext !== 'undefined' && typeof ResizeObserver !== 'undefined' ? 'drawn' : 'unavailable'
  )
  const moving = wanted && movement !== 'still'
  const pace = PACE[movement]
  const ink = INK[strength]
  const kept = KEPT[behindText]
  const settings: SceneSettings = { moving, pace, ink, kept, zoom, framesPerSecond, always, quiet, start }
  const settingsRef = useRef(settings)
  settingsRef.current = settings
  const stageRef = useRef<SceneStage>(undefined)

  useEffect(() => {
    const view = viewRef.current
    const canvas = canvasRef.current
    if (!view || !canvas) return
    const changed = (next: SceneState) => {
      if (next === 'unavailable') {
        stageRef.current?.dispose()
        stageRef.current = undefined
      }
      setState(next)
    }
    // Disposing gives the canvas's context up for good, so an effect that is undone at once, as
    // StrictMode does, must not have taken it.
    let stopped = false
    queueMicrotask(() => {
      if (stopped) return
      stageRef.current = startScene(
        view,
        canvas,
        rightRef.current,
        scene,
        settingsRef.current,
        () => onFrameRef.current,
        changed
      )
      if (!stageRef.current) setState('unavailable')
    })
    return () => {
      stopped = true
      stageRef.current?.dispose()
      stageRef.current = undefined
    }
  }, [scene])

  useEffect(() => {
    stageRef.current?.update(settingsRef.current)
  }, [moving, pace, ink, kept, zoom, framesPerSecond, always, quiet, start])

  const onFallbackChangeRef = useRef(onFallbackChange)
  onFallbackChangeRef.current = onFallbackChange
  const showingFallback = state !== 'drawn'
  useEffect(() => {
    onFallbackChangeRef.current?.(showingFallback)
  }, [showingFallback])

  if (state === 'unavailable') return fallback ?? null
  // While the context is lost the canvas stays, hidden, to hear when it is restored.
  const canvas = (
    <div
      ref={viewRef}
      aria-hidden="true"
      className={cn(
        'pointer-events-none size-full overflow-hidden',
        sides && 'relative',
        state === 'lost' && 'invisible',
        className
      )}
    >
      <canvas
        ref={canvasRef}
        data-slot="scene-backdrop"
        className="block size-full font-mono text-chat-foreground-strong"
      />
      {sides && <canvas ref={rightRef} data-slot="scene-backdrop" className="absolute top-0" />}
    </div>
  )
  // The canvas keeps its place among its siblings, so React never replaces it.
  return (
    <>
      {state === 'lost' ? <div className="absolute inset-0">{fallback}</div> : null}
      {canvas}
    </>
  )
}
