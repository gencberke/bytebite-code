// Design (prototype, GEN-271, GEN-272): the ocean seen from above, drawn in characters behind a
// surface.
import { useEffect, useMemo, useRef, useState } from 'react'
import { cn } from '@/lib/class-names'
import { motionReduced } from '@/lib/motion-preference'
import { createOceanRenderer, type OceanCalm, type OceanLook, type OceanWater } from './ocean-renderer'
import { oceanSprites } from './ocean-sprites'
import { placeSwimmers, swimmerBuffer } from './ocean-swimmers'

export type { OceanCalm } from './ocean-renderer'

/** What one drawn frame cost, for the prototype's readout. */
export type OceanFrame = {
  cols: number
  rows: number
  /** Milliseconds of script the frame took: placing the swimmers and issuing the two draws. */
  scriptMs: number
  /** Frames drawn since the scene started, and seconds of scene time. */
  frames: number
  time: number
}

/** How much light the water carries, from a few thin lines to a full net with a glow beside it. */
export type OceanWaterDensity = 'sparse' | 'medium' | 'dense'

const WATER: Record<OceanWaterDensity, OceanWater> = {
  sparse: { sharpness: 28, glow: 0 },
  medium: { sharpness: 16, glow: 0.5 },
  dense: { sharpness: 9, glow: 1 }
}

/**
 * Composed moments, in seconds of scene time, for a window about as wide as New session's default:
 * ByteBite whole and clear of the quiet zone, heading a different way in each; the manta, the
 * school and the turtle whole in view and nothing within reach of another. A still scene shows
 * one; moving starts from it.
 */
export const OCEAN_MOMENTS = [1372.5, 1034.5, 1467, 720.5] as const

type OceanSceneProps = {
  /** Whether the scene moves. A still scene is drawn once and again only when it must be. */
  moving?: boolean
  /** Frames a second while moving. Characters change in steps, so a low rate reads as intended. */
  framesPerSecond?: number
  /**
   * Moves whatever the Motion setting and the window's focus are. Only for looking at the
   * prototype and measuring it: the app never sets it.
   */
  always?: boolean
  water?: OceanWaterDensity
  /** Where to keep quiet, with its half-width and half-height in CSS pixels. */
  calm?: OceanCalm
  /** Which of `OCEAN_MOMENTS` to show. Without it, each visit picks one. */
  moment?: number
  onFrame?: (frame: OceanFrame) => void
  className?: string
}

/** The font size of the scene's characters, in CSS pixels: the `ascii-art` hero size. */
const FONT_SIZE = 6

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

/** The swimmers take the text color; the water's light takes `--ocean-water`, the scene's own. */
function lookOf(canvas: HTMLCanvasElement): OceanLook {
  const style = getComputedStyle(canvas)
  const ink = channels(style.color)
  const lightInk = 0.2126 * ink[0] + 0.7152 * ink[1] + 0.0722 * ink[2] > 0.5
  return {
    ink,
    water: channels(style.getPropertyValue('--ocean-water')),
    // On white, saturated blue reads louder than gray ink, so the water steps back further.
    waterStrength: lightInk ? 0.5 : 0.4,
    inkStrength: lightInk ? 0.38 : 0.5
  }
}

type OceanSettings = {
  moving: boolean
  framesPerSecond: number
  always: boolean
  water: OceanWaterDensity
  calm: OceanCalm | undefined
  /** Seconds of scene time the scene shows when it starts or its moment changes. */
  start: number
}

/** The scene's life on one canvas: made once, then told when its settings change. */
type OceanStage = { update(settings: OceanSettings): void; dispose(): void }

/**
 * Draws the scene on `canvas` and keeps it fitted, inked and moving as `settings` and the page
 * allow. Returns nothing where WebGL 2 is unavailable.
 */
function startOcean(
  canvas: HTMLCanvasElement,
  sprites: HTMLImageElement,
  initial: OceanSettings,
  listener: () => ((frame: OceanFrame) => void) | undefined
): OceanStage | undefined {
  const renderer = createOceanRenderer(canvas, sprites)
  if (!renderer) return undefined

  let settings = initial
  const swimmers = swimmerBuffer()
  let aspect = 1
  let scale = 1
  let time = settings.start
  let frames = 0
  let last = 0
  let timer = 0
  let request = 0
  let onScreen = true
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)')

  const draw = () => {
    const started = performance.now()
    renderer.draw(time, placeSwimmers(time, aspect, swimmers))
    frames++
    listener()?.({ ...renderer.grid(), scriptMs: performance.now() - started, frames, time })
  }
  const placeCalm = () => {
    const { calm } = settings
    renderer.setCalm(calm && { ...calm, width: calm.width * scale, height: calm.height * scale })
  }
  // Sized in whole device pixels, so every character lands on the pixel grid and stays sharp. The
  // exact device box is used where the browser gives one that agrees with the pixel ratio; an
  // emulated ratio, as in a capture, leaves it at the screen's own.
  const fit = (entry?: ResizeObserverEntry) => {
    scale = window.devicePixelRatio || 1
    const box = canvas.getBoundingClientRect()
    let width = Math.round(box.width * scale)
    let height = Math.round(box.height * scale)
    const exact = entry?.devicePixelContentBoxSize?.[0]
    if (exact && Math.abs(exact.inlineSize - width) <= 1 && Math.abs(exact.blockSize - height) <= 1) {
      width = exact.inlineSize
      height = exact.blockSize
    }
    if (width < 1 || height < 1) return
    renderer.resize(width, height, getComputedStyle(canvas).fontFamily, FONT_SIZE * scale)
    aspect = renderer.grid().aspect
    placeCalm()
    renderer.setLook(lookOf(canvas))
    draw()
  }

  const shouldMove = () =>
    settings.moving &&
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
        if (last) time += Math.min((now - last) / 1000, 0.25)
        last = now
        draw()
        if (shouldMove()) next()
        else halt()
      })
    }, 1000 / settings.framesPerSecond)
  }
  const sync = () => {
    if (shouldMove()) {
      if (!timer && !request) next()
    } else halt()
  }

  const resized = new ResizeObserver(([entry]) => fit(entry))
  try {
    resized.observe(canvas, { box: 'device-pixel-content-box' })
  } catch {
    // WebKit has no device-pixel box; the CSS box rounded to device pixels stands in.
    resized.observe(canvas)
  }
  // A move to a display of another density changes the pixels but not the CSS box.
  let resolution = window.matchMedia(`(resolution: ${scale}dppx)`)
  const resolutionChanged = () => {
    resolution.removeEventListener('change', resolutionChanged)
    fit()
    resolution = window.matchMedia(`(resolution: ${scale}dppx)`)
    resolution.addEventListener('change', resolutionChanged)
  }
  resolution.addEventListener('change', resolutionChanged)
  const seen =
    typeof IntersectionObserver === 'undefined'
      ? undefined
      : new IntersectionObserver(([entry]) => {
          onScreen = entry?.isIntersecting ?? true
          sync()
        })
  seen?.observe(canvas)
  // The theme changes the colors the scene is inked in; the Motion setting whether it moves.
  const themed = new MutationObserver(() => {
    renderer.setLook(lookOf(canvas))
    draw()
    sync()
  })
  themed.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ['class', 'data-theme', 'data-palette', 'data-motion', 'style']
  })
  document.addEventListener('visibilitychange', sync)
  window.addEventListener('focus', sync)
  window.addEventListener('blur', sync)
  reduced.addEventListener('change', sync)

  renderer.setWater(WATER[settings.water])
  fit()
  sync()

  return {
    update(next) {
      const previous = settings
      settings = next
      if (next.water !== previous.water) renderer.setWater(WATER[next.water])
      if (next.calm !== previous.calm) placeCalm()
      if (next.start !== previous.start) time = next.start
      // A new rate takes effect from the next frame.
      if (next.framesPerSecond !== previous.framesPerSecond) halt()
      draw()
      sync()
    },
    dispose() {
      halt()
      resized.disconnect()
      resolution.removeEventListener('change', resolutionChanged)
      seen?.disconnect()
      themed.disconnect()
      document.removeEventListener('visibilitychange', sync)
      window.removeEventListener('focus', sync)
      window.removeEventListener('blur', sync)
      reduced.removeEventListener('change', sync)
      renderer.dispose()
    }
  }
}

/**
 * The scene on a canvas that fills its box. It is decoration: assistive technology skips it and it
 * takes no pointer. It moves only while it is asked to, motion is not reduced (Settings,
 * Appearance, Motion; System follows the system's setting), the window is visible and focused,
 * and the canvas is on screen; otherwise it rests on its last frame and costs nothing. The scene
 * is set up once for its canvas; a change of props updates it in place.
 */
export function OceanScene({
  moving = false,
  framesPerSecond = 12,
  always = false,
  water = 'medium',
  calm,
  moment,
  onFrame,
  className
}: OceanSceneProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const onFrameRef = useRef(onFrame)
  onFrameRef.current = onFrame
  const [visit] = useState(() => Math.floor(Math.random() * OCEAN_MOMENTS.length))
  const start = OCEAN_MOMENTS[(moment ?? visit) % OCEAN_MOMENTS.length] ?? OCEAN_MOMENTS[0]
  // The calm zone by value, so a parent that rebuilds the object each render changes nothing.
  const { x: calmX, y: calmY, width: calmWidth, height: calmHeight } = calm ?? {}
  const calmZone = useMemo(
    () =>
      calmX === undefined || calmY === undefined || calmWidth === undefined || calmHeight === undefined
        ? undefined
        : { x: calmX, y: calmY, width: calmWidth, height: calmHeight },
    [calmX, calmY, calmWidth, calmHeight]
  )
  const settings: OceanSettings = { moving, framesPerSecond, always, water, calm: calmZone, start }
  const settingsRef = useRef(settings)
  settingsRef.current = settings
  const stageRef = useRef<OceanStage>(undefined)

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas || typeof ResizeObserver === 'undefined') return
    let stopped = false
    const sheet = new Image()
    sheet.onload = () => {
      if (stopped) return
      stageRef.current = startOcean(canvas, sheet, settingsRef.current, () => onFrameRef.current)
    }
    sheet.src = oceanSprites.sheet
    return () => {
      stopped = true
      stageRef.current?.dispose()
      stageRef.current = undefined
    }
  }, [])

  useEffect(() => {
    stageRef.current?.update(settingsRef.current)
  }, [moving, framesPerSecond, always, water, calmZone, start])

  return (
    <canvas
      ref={canvasRef}
      data-slot="ocean-scene"
      aria-hidden="true"
      className={cn('pointer-events-none block size-full font-mono text-chat-foreground-strong', className)}
    />
  )
}
