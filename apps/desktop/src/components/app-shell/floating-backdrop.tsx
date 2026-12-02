// Design (pending, GEN-289): the art behind the whole window in the floating layout.
import type { RefObject } from 'react'
import { OceanScene } from '@/components/brand/ocean-scene'

type FloatingBackdropProps = {
  /** Whether the scene may move; it still rests under the Motion setting, as on New session. */
  moving: boolean
  /** What the scene keeps quiet around: the reading column. */
  quiet?: RefObject<HTMLElement | null>
  /** Which of the scene's moments to show; fixtures fix one so pictures repeat. */
  moment?: number
}

/**
 * The ocean scene (D-68) over a soft vertical tone, filling the window behind every card; it fades
 * in below the window bar so the bar's controls stay clear of it. Where
 * WebGL 2 is missing, the New session glow and its dot grid stand in, as they do there.
 */
export function FloatingBackdrop({ moving, quiet, moment }: FloatingBackdropProps) {
  return (
    <div
      aria-hidden="true"
      data-slot="floating-backdrop"
      className="pointer-events-none absolute inset-0 floating-backdrop"
    >
      <div className="absolute inset-0 floating-scene">
        <OceanScene
          moving={moving}
          quiet={quiet}
          moment={moment}
          fallback={<div className="new-session-glow size-full" />}
        />
      </div>
    </div>
  )
}
