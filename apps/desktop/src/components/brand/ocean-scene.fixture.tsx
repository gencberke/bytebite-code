// Design (prototype, GEN-271): the ocean scene in characters, to judge whether it is worth
// building and what it costs. Still and moving on its own, then behind the New session greeting.
// The moving states print what each frame costs; `cost` times a large window's frame.
import { useEffect, useRef, useState } from 'react'
import { NewSessionDemo } from '@/components/new-session/new-session-demo'
import { gitProject } from '@/components/new-session/new-session-samples'
import { defineFixture } from '@/fixtures/define-fixture'
import { createOceanRenderer } from './ocean-renderer'
import { OceanScene, type OceanFrame } from './ocean-scene'
import { oceanSprites } from './ocean-sprites'
import { swimmersAt } from './ocean-swimmers'

function Frame({ moving, always = false }: { moving: boolean; always?: boolean }) {
  const [frame, setFrame] = useState<OceanFrame>()
  return (
    <div className="flex w-240 flex-col gap-2 bg-chat-canvas p-4">
      <div className="h-150">
        <OceanScene moving={moving} always={always} onFrame={setFrame} />
      </div>
      <p data-slot="ocean-readout" className="text-xs text-chat-foreground-faint tabular-nums">
        {frame
          ? `${frame.cols} × ${frame.rows} characters · frame ${frame.frames} · ${frame.scriptMs.toFixed(2)} ms of script · ${frame.time.toFixed(1)} s`
          : 'Not drawn: WebGL 2 is unavailable here.'}
      </p>
    </div>
  )
}

export const still = defineFixture({ render: () => <Frame moving={false} /> })

/** Moves whatever the motion preference and focus are, so it can be looked at and measured. */
export const moving = defineFixture({ render: () => <Frame moving always /> })

/** As the app would show it: at rest where reduced motion is asked or the window is not focused. */
export const movingWithPreferences = defineFixture({ render: () => <Frame moving /> })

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
    const sheet = new Image()
    sheet.onload = () => {
      const renderer = createOceanRenderer(canvas, sheet)
      const gl = canvas.getContext('webgl2')
      if (!renderer || !gl) return setResult('WebGL 2 is unavailable here.')
      const scale = window.devicePixelRatio || 1
      renderer.resize(LARGE.width * scale, LARGE.height * scale, getComputedStyle(canvas).fontFamily, 6 * scale)
      const pixel = new Uint8Array(4)
      const frame = (time: number) => {
        renderer.draw(time, (aspect) => swimmersAt(time, aspect))
        // Reading a pixel back makes the GPU finish the frame before the clock is read.
        gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel)
      }
      for (let i = 0; i < 20; i++) frame(i / 12)
      const started = performance.now()
      for (let i = 0; i < RUNS; i++) frame(i / 12)
      const each = (performance.now() - started) / RUNS
      const { cols, rows } = renderer.grid()
      setResult(
        `${canvas.width} × ${canvas.height} device pixels · ${cols} × ${rows} characters · ${each.toFixed(2)} ms a frame, script and GPU · ${((each * 12) / 10).toFixed(1)}% of one core at 12 frames a second`
      )
    }
    sheet.src = oceanSprites.sheet
  }, [])
  return (
    <div className="flex w-240 flex-col gap-2 bg-chat-canvas p-4">
      <canvas ref={canvasRef} aria-hidden="true" className="h-150 w-full font-mono" />
      <p data-slot="ocean-cost" className="text-xs text-chat-foreground-faint tabular-nums">
        {result}
      </p>
    </div>
  )
}

export const cost = defineFixture({ render: () => <Cost /> })

/** The scene where the dot grid and the hammerhead are today; the greeting and composer stay. */
function BehindNewSession({ moving: moves }: { moving: boolean }) {
  return (
    <div className="relative isolate flex h-150 w-240 flex-col bg-chat-canvas">
      <div className="absolute inset-0 -z-10">
        <OceanScene moving={moves} always={moves} />
      </div>
      <NewSessionDemo location={gitProject} art={<div className="h-40" />} />
    </div>
  )
}

export const behindNewSession = defineFixture({ render: () => <BehindNewSession moving={false} /> })

export const behindNewSessionMoving = defineFixture({ render: () => <BehindNewSession moving /> })
