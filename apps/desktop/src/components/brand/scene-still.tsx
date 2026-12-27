import { useEffect, useRef } from 'react'
import { cn } from '@/lib/class-names'
import { FONT_SIZE, lookOf } from './scene-backdrop'
import type { Scene } from './scene-definition'
import { isPainted, pictureOf, type AnyScene } from './scene-picture'
import { createSceneRenderer } from './scene-renderer'
import { sceneOf, type SceneId } from './scenes'

/**
 * The scene is drawn this many times larger than the picture and scaled down, so its outlines stay
 * whole where single characters would be too small to read.
 */
const REDUCTION = 4

/** Scaling down thins the ink; this brings it back. */
const INK = 2.4

/** Draws one moment of the scene into `target`, giving its WebGL context back at once. */
function drawStill(target: HTMLCanvasElement, scene: AnyScene) {
  const box = target.getBoundingClientRect()
  const scale = window.devicePixelRatio || 1
  const width = Math.round(box.width * scale)
  const height = Math.round(box.height * scale)
  const context = target.getContext('2d')
  if (width < 1 || height < 1 || !context) return
  const buffer = document.createElement('canvas')
  const renderer = createSceneRenderer(buffer, scene)
  if (!renderer) return
  try {
    const { characters, ink } = isPainted(scene) ? scene : { characters: FONT_SIZE, ink: 1 }
    // One device pixel for each CSS pixel of the large drawing is enough: it is only scaled down.
    const large = { width: Math.round(box.width * REDUCTION), height: Math.round(box.height * REDUCTION) }
    renderer.resize(large.width, large.height, getComputedStyle(target).fontFamily, characters)
    const look = lookOf(target)
    renderer.setLook({
      ...look,
      fieldStrength: Math.min(1, look.fieldStrength * ink * INK),
      inkStrength: Math.min(1, look.inkStrength * ink * INK)
    })
    const time = scene.moments[0] ?? 0
    renderer.draw(time, pictureOf(scene)(time, renderer.grid()))
    target.width = width
    target.height = height
    context.imageSmoothingQuality = 'high'
    // Halving in steps averages every character; one long step would skip most of them.
    let from = { image: buffer, ...large }
    while (from.width > width * 1.5) {
      const half = document.createElement('canvas')
      half.width = Math.max(width, Math.round(from.width / 2))
      half.height = Math.max(height, Math.round(from.height / 2))
      half.getContext('2d')?.drawImage(from.image, 0, 0, from.width, from.height, 0, 0, half.width, half.height)
      from = { image: half, width: half.width, height: half.height }
    }
    context.drawImage(from.image, 0, 0, from.width, from.height, 0, 0, width, height)
  } finally {
    renderer.dispose()
  }
}

// One still at a time, each in its own task: a page of them neither blocks its first paint nor holds
// more than one WebGL context.
let queue = Promise.resolve()

/**
 * A small still picture of a scene, drawn from the scene itself in the window's own colors. It is
 * redrawn when those change and stays blank where WebGL 2 is unavailable.
 */
export function SceneStill({ scene: chosen, className }: { scene: SceneId | Scene; className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const target = canvas.current
    if (!target || typeof WebGL2RenderingContext === 'undefined') return
    let gone = false
    const draw = () => {
      queue = queue
        .then(() => new Promise<void>((resolve) => setTimeout(resolve)))
        .then(() => {
          if (!gone) drawStill(target, typeof chosen === 'string' ? sceneOf(chosen) : chosen)
        })
        // A picture that cannot be drawn leaves its tile with the scene's name.
        .catch(() => undefined)
    }
    draw()
    const themed = new MutationObserver(draw)
    themed.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ['class', 'data-theme', 'data-palette', 'data-contrast']
    })
    return () => {
      gone = true
      themed.disconnect()
    }
  }, [chosen])
  return (
    <canvas
      ref={canvas}
      aria-hidden="true"
      data-slot="scene-still"
      className={cn('font-mono text-chat-foreground-strong', className)}
    />
  )
}
