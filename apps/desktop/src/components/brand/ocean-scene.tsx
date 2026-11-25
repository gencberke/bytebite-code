// Design (prototype, GEN-271): the ocean seen from above, drawn in characters behind a surface.
import { useEffect, useRef } from 'react'
import { cn } from '@/lib/class-names'
import { motionReduced } from '@/lib/motion-preference'
import { createOceanRenderer, type OceanLook } from './ocean-renderer'
import { oceanSprites } from './ocean-sprites'
import { swimmersAt } from './ocean-swimmers'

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
  onFrame?: (frame: OceanFrame) => void
  className?: string
}

/** The font size of the scene's characters, in CSS pixels: the `ascii-art` hero size. */
const FONT_SIZE = 6
/** The moment a still scene shows, chosen so the swimmers are well placed. */
const STILL_TIME = 12

/**
 * The water's light takes a faint sea blue; the swimmers keep the text color. A pending accent:
 * it becomes a theme token if the scene is adopted.
 */
const WATER_ON_DARK: [number, number, number] = [0.42, 0.7, 0.9]
const WATER_ON_LIGHT: [number, number, number] = [0.1, 0.4, 0.62]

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

function lookOf(canvas: HTMLCanvasElement): OceanLook {
  const ink = channels(getComputedStyle(canvas).color)
  const lightInk = 0.2126 * ink[0] + 0.7152 * ink[1] + 0.0722 * ink[2] > 0.5
  return {
    ink,
    water: lightInk ? WATER_ON_DARK : WATER_ON_LIGHT,
    waterStrength: lightInk ? 0.5 : 0.6,
    inkStrength: lightInk ? 0.38 : 0.44
  }
}

/**
 * The scene on a canvas that fills its box. It is decoration: assistive technology skips it and it
 * takes no pointer. It moves only while it is asked to, motion is not reduced (Settings,
 * Appearance, Motion; System follows the system's setting), the window is visible and focused,
 * and the canvas is on screen; otherwise it rests on its last frame and costs nothing.
 */
export function OceanScene({
  moving = false,
  framesPerSecond = 12,
  always = false,
  onFrame,
  className
}: OceanSceneProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const onFrameRef = useRef(onFrame)
  onFrameRef.current = onFrame

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas || typeof ResizeObserver === 'undefined') return
    let stopped = false
    let cleanup = () => undefined as void

    const sheet = new Image()
    sheet.onload = () => {
      if (stopped) return
      const renderer = createOceanRenderer(canvas, sheet)
      if (!renderer) return

      let time = moving ? 0 : STILL_TIME
      let frames = 0
      let last = 0
      let timer = 0
      let request = 0
      let onScreen = true
      const reduced = window.matchMedia('(prefers-reduced-motion: reduce)')

      const draw = () => {
        const started = performance.now()
        renderer.draw(time, (aspect) => swimmersAt(time, aspect))
        frames++
        onFrameRef.current?.({ ...renderer.grid(), scriptMs: performance.now() - started, frames, time })
      }
      const fit = () => {
        const scale = window.devicePixelRatio || 1
        const box = canvas.getBoundingClientRect()
        if (box.width < 1 || box.height < 1) return
        const font = getComputedStyle(canvas).fontFamily
        renderer.resize(Math.round(box.width * scale), Math.round(box.height * scale), font, FONT_SIZE * scale)
        renderer.setLook(lookOf(canvas))
        draw()
      }

      const shouldMove = () =>
        moving && !document.hidden && onScreen && (always || (!motionReduced() && document.hasFocus()))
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
        }, 1000 / framesPerSecond)
      }
      const sync = () => {
        if (shouldMove()) {
          if (!timer && !request) next()
        } else halt()
      }

      const resized = new ResizeObserver(fit)
      resized.observe(canvas)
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
      fit()
      sync()

      cleanup = () => {
        halt()
        resized.disconnect()
        seen?.disconnect()
        themed.disconnect()
        document.removeEventListener('visibilitychange', sync)
        window.removeEventListener('focus', sync)
        window.removeEventListener('blur', sync)
        reduced.removeEventListener('change', sync)
        renderer.dispose()
      }
    }
    sheet.src = oceanSprites.sheet

    return () => {
      stopped = true
      cleanup()
    }
  }, [moving, framesPerSecond, always])

  return (
    <canvas
      ref={canvasRef}
      data-slot="ocean-scene"
      aria-hidden="true"
      className={cn('pointer-events-none block size-full font-mono text-chat-foreground-strong', className)}
    />
  )
}
