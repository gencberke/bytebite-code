// Design (prototype, GEN-271, GEN-272): the ocean scene in characters, to judge its look and what
// it costs. Still and moving on its own, then behind the New session greeting in each water
// density, with and without the Turn sketch, and its composed moments. Moving states count their
// frames in `data-frames` for scripts/ocean-scene-cost.mjs; `cost` times a large window's frame.
import { useEffect, useRef, useState } from 'react'
import { NewSessionDemo } from '@/components/new-session/new-session-demo'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { gitProject } from '@/components/new-session/new-session-samples'
import { defineFixture } from '@/fixtures/define-fixture'
import { createOceanRenderer } from './ocean-renderer'
import {
  OCEAN_MOMENTS,
  OceanScene,
  type OceanFrame,
  type OceanWaterDensity
} from './ocean-scene'
import { oceanSprites } from './ocean-sprites'
import { placeSwimmers, swimmerBuffer } from './ocean-swimmers'

/**
 * Writes each frame's count, and with `text` its numbers, straight into the page, so the readout
 * adds no React rendering; without text it changes only an attribute and adds no layout either.
 */
function useReadout({ text = false } = {}) {
  const ref = useRef<HTMLParagraphElement>(null)
  const onFrame = (frame: OceanFrame) => {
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
        <OceanScene moving={moving} always={always} moment={0} onFrame={readout.onFrame} />
      </div>
      <p ref={readout.ref} data-slot="ocean-readout" className="text-xs text-chat-foreground-faint tabular-nums">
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
 * The quiet zone under the greeting and the composer: centered on them and a little larger than the
 * composer's column. The drawing's place above the greeting stays open for ByteBite.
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
    const sheet = new Image()
    sheet.onload = () => {
      const renderer = createOceanRenderer(canvas, sheet)
      const gl = canvas.getContext('webgl2')
      if (!renderer || !gl) return setResult('WebGL 2 is unavailable here.')
      const scale = window.devicePixelRatio || 1
      renderer.resize(LARGE.width * scale, LARGE.height * scale, getComputedStyle(canvas).fontFamily, 6 * scale)
      renderer.setWater({ sharpness: 16, glow: 0.5 })
      renderer.setCalm({ ...CALM, width: CALM.width * scale, height: CALM.height * scale })
      const { cols, rows, aspect } = renderer.grid()
      const swimmers = swimmerBuffer()
      const pixel = new Uint8Array(4)
      const frame = (time: number) => {
        renderer.draw(time, placeSwimmers(time, aspect, swimmers))
        // Reading a pixel back makes the GPU finish the frame before the clock is read.
        gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel)
      }
      for (let i = 0; i < 20; i++) frame(i / 12)
      const started = performance.now()
      for (let i = 0; i < RUNS; i++) frame(i / 12)
      const each = (performance.now() - started) / RUNS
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

type BehindProps = {
  moving?: boolean
  water?: OceanWaterDensity
  /** Keeps the Turn sketch in front of the scene, as today's New session has it. */
  sketch?: boolean
  moment?: number
}

/** The scene in place of the glow and dot grid; the greeting and composer stay. */
function BehindNewSession({ moving = false, water, sketch = false, moment = 0 }: BehindProps) {
  const readout = useReadout()
  return (
    <div className="relative flex h-150 w-240 flex-col bg-chat-canvas">
      <NewSessionDemo
        location={gitProject}
        art={sketch ? undefined : <div className="h-40" />}
        backdrop={
          <OceanScene
            moving={moving}
            always={moving}
            water={water}
            calm={CALM}
            moment={moment}
            onFrame={readout.onFrame}
          />
        }
      />
      <p ref={readout.ref} data-slot="ocean-readout" hidden />
    </div>
  )
}

export const behindNewSession = defineFixture({ render: () => <BehindNewSession /> })

export const behindNewSessionSparse = defineFixture({ render: () => <BehindNewSession water="sparse" /> })

export const behindNewSessionDense = defineFixture({ render: () => <BehindNewSession water="dense" /> })

/** Open question 1 of the plan: the Turn sketch stays in front of the scene. */
export const behindNewSessionWithSketch = defineFixture({ render: () => <BehindNewSession sketch /> })

export const behindNewSessionMoving = defineFixture({ render: () => <BehindNewSession moving /> })

const DENSITIES: OceanWaterDensity[] = ['sparse', 'medium', 'dense']

/** The water's density switched live on one scene, which also shows the scene updating in place. */
function ChooseWater() {
  const [water, setWater] = useState<OceanWaterDensity>('medium')
  return (
    <div className="flex flex-col gap-2">
      <ToggleGroup
        type="single"
        value={water}
        onValueChange={(next) => next && setWater(next as OceanWaterDensity)}
        aria-label="Water"
      >
        {DENSITIES.map((density) => (
          <ToggleGroupItem key={density} value={density} className="capitalize">
            {density}
          </ToggleGroupItem>
        ))}
      </ToggleGroup>
      <BehindNewSession water={water} />
    </div>
  )
}

export const chooseWater = defineFixture({ render: () => <ChooseWater /> })

/** Every composed moment a visit may show, behind New session. */
export const moments = defineFixture({
  render: () => (
    <div className="grid w-max grid-cols-2 gap-3">
      {OCEAN_MOMENTS.map((time, index) => (
        <BehindNewSession key={time} moment={index} />
      ))}
    </div>
  )
})
