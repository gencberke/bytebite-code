// The scenes behind New session: still and moving on their own, each behind the greeting, and the
// composed moments a visit may start from. Moving states count their frames in `data-frames` for
// scripts/scene-backdrop-cost.mjs; `cost` times a large window's frame.
import { useEffect, useRef, useState } from 'react'
import { NewSessionDemo } from '@/components/new-session/new-session-demo'
import { gitProject } from '@/components/new-session/new-session-samples'
import { defineFixture } from '@/fixtures/define-fixture'
import { lookOf, SceneBackdrop, type SceneFrame } from './scene-backdrop'
import { pictureOf } from './scene-picture'
import { createSceneRenderer } from './scene-renderer'
import { sceneOf, type SceneId } from './scenes'

/**
 * Writes each frame's count, and with `text` its numbers, straight into the page, so the readout
 * adds no React rendering; without text it changes only an attribute and adds no layout either.
 */
function useReadout({ text = false } = {}) {
  const ref = useRef<HTMLParagraphElement>(null)
  const onFrame = (frame: SceneFrame) => {
    const readout = ref.current
    if (!readout) return
    readout.dataset.frames = String(frame.frames)
    if (text)
      readout.textContent = `${frame.cols} × ${frame.rows} characters · frame ${frame.frames} · ${frame.scriptMs.toFixed(2)} ms of script · ${frame.time.toFixed(1)} s`
  }
  return { ref, onFrame }
}

function Frame({ moving, always = false }: { moving: boolean; always?: boolean }) {
  const readout = useReadout({ text: true })
  return (
    <div className="flex w-240 flex-col gap-2 bg-chat-canvas p-4">
      <div className="h-150">
        <SceneBackdrop moving={moving} always={always} moment={0} onFrame={readout.onFrame} />
      </div>
      <p ref={readout.ref} data-slot="scene-readout" className="text-xs text-chat-foreground-faint tabular-nums">
        Not drawn: WebGL 2 is unavailable here.
      </p>
    </div>
  )
}

export const still = defineFixture({ render: () => <Frame moving={false} /> })

/** Moves whatever the Motion setting and focus are, so it can be looked at and measured. */
export const moving = defineFixture({ render: () => <Frame moving always /> })

/** As the app would show it: at rest where motion is reduced or the window is not focused. */
export const movingWithPreferences = defineFixture({ render: () => <Frame moving /> })

/**
 * The quiet zone New session's greeting and composer give the cost measurement in its window:
 * middle in shares of the canvas, half sizes in CSS pixels.
 */
const CALM = { x: 0.5, y: 0.64, width: 500, height: 135 }

/** A large window's worth of canvas, in CSS pixels, for the cost measurement. */
const LARGE = { width: 1600, height: 1000 }
const RUNS = 300

/**
 * Draws many frames back to back on a large canvas and waits for the GPU after each, so the time
 * for one frame is script and GPU together. The scene in the app draws 12 of these a second.
 */
function Cost() {
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const [result, setResult] = useState('Measuring…')
  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas) return
    const measure = () => {
      const scene = sceneOf('ocean')
      const renderer = createSceneRenderer(canvas, scene)
      const gl = canvas.getContext('webgl2')
      if (!renderer || !gl) return setResult('WebGL 2 is unavailable here.')
      const scale = window.devicePixelRatio || 1
      renderer.resize(LARGE.width * scale, LARGE.height * scale, getComputedStyle(canvas).fontFamily, 6 * scale)
      // Inked as the visible scenes are: with no look, every character is transparent.
      renderer.setLook(lookOf(canvas))
      renderer.setCalm({ ...CALM, width: CALM.width * scale, height: CALM.height * scale, kept: 0 })
      const grid = renderer.grid()
      const pictureAt = pictureOf(scene)
      const pixel = new Uint8Array(4)
      const frame = (time: number) => {
        renderer.draw(time, pictureAt(time, grid))
        // Reading a pixel back makes the GPU finish the frame before the clock is read.
        gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel)
      }
      for (let i = 0; i < 20; i++) frame(i / 12)
      const started = performance.now()
      for (let i = 0; i < RUNS; i++) frame(i / 12)
      const each = (performance.now() - started) / RUNS
      setResult(
        `${canvas.width} × ${canvas.height} device pixels · ${grid.cols} × ${grid.rows} characters · ${each.toFixed(2)} ms a frame, script and GPU · ${((each * 12) / 10).toFixed(1)}% of one core at 12 frames a second`
      )
    }
    measure()
  }, [])
  return (
    <div className="flex w-240 flex-col gap-2 bg-chat-canvas p-4">
      <canvas ref={canvasRef} aria-hidden="true" className="h-150 w-full font-mono text-chat-foreground-strong" />
      <p data-slot="scene-cost" className="text-xs text-chat-foreground-faint tabular-nums">
        {result}
      </p>
    </div>
  )
}

export const cost = defineFixture({ render: () => <Cost /> })

type BehindProps = {
  scene?: SceneId
  moving?: boolean
  moment?: number
}

/** New session as the app shows it, with the scene's settings chosen here. */
function BehindNewSession({ scene, moving = false, moment = 0 }: BehindProps) {
  const readout = useReadout()
  return (
    <div className="relative flex h-150 w-240 flex-col bg-chat-canvas">
      <NewSessionDemo
        location={gitProject}
        backdrop={(quiet) => (
          <SceneBackdrop
            scene={scene}
            moving={moving}
            always={moving}
            quiet={quiet}
            moment={moment}
            onFrame={readout.onFrame}
          />
        )}
      />
      <p ref={readout.ref} data-slot="scene-readout" hidden />
    </div>
  )
}

export const behindNewSession = defineFixture({ render: () => <BehindNewSession /> })

export const behindNewSessionMoving = defineFixture({ render: () => <BehindNewSession moving /> })

const behindMoving = (scene: SceneId) =>
  defineFixture({ render: () => <BehindNewSession key={scene} scene={scene} moving /> })

export const orbit = behindMoving('orbit')

export const koiPond = behindMoving('koiPond')

export const meadow = behindMoving('meadow')

export const migration = behindMoving('migration')

export const wormRoad = behindMoving('wormRoad')

/** Every composed moment a visit may show, behind New session. */
const momentsOf = (scene: SceneId) =>
  defineFixture({
    render: () => (
      <div className="grid w-max grid-cols-2 gap-3">
        {sceneOf(scene).moments.map((time, index) => (
          <BehindNewSession key={time} scene={scene} moment={index} />
        ))}
      </div>
    )
  })

export const oceanMoments = momentsOf('ocean')

export const orbitMoments = momentsOf('orbit')

export const koiPondMoments = momentsOf('koiPond')

export const meadowMoments = momentsOf('meadow')

export const migrationMoments = momentsOf('migration')

export const wormRoadMoments = momentsOf('wormRoad')
