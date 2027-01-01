// Proposed, not approved: still glass behind New session in the theme's own color, beside today's ocean.
import type { ReactNode, RefObject } from 'react'
import { NewSessionDemo } from '@/components/new-session/new-session-demo'
import { gitProject } from '@/components/new-session/new-session-samples'
import { defineFixture } from '@/fixtures/define-fixture'
import { GlassBackdrop, type GlassKind } from './glass-backdrop'
import { SceneBackdrop } from './scene-backdrop'

function Launch({ backdrop }: { backdrop: (quiet: RefObject<HTMLElement | null>) => ReactNode }) {
  return (
    <div className="relative flex h-150 w-full flex-col bg-chat-canvas">
      <NewSessionDemo location={gitProject} backdrop={backdrop} />
    </div>
  )
}

const behind = (glass: GlassKind, { width = 960, kept }: { width?: number; kept?: number } = {}) =>
  defineFixture({
    width,
    render: () => <Launch backdrop={(quiet) => <GlassBackdrop glass={glass} quiet={quiet} kept={kept} />} />
  })

export const wave = behind('wave')

export const reeded = behind('reeded')

export const frosted = behind('frosted')

/** Nothing stays behind the text, as the scenes' default Behind text has it. */
export const waveClear = behind('wave', { kept: 0 })

export const waveNarrow = behind('wave', { width: 480 })

/** Today's ocean first, then the three glasses. */
export const comparison = defineFixture({
  width: 1932,
  render: () => (
    <div className="grid grid-cols-2 gap-3">
      <Launch backdrop={(quiet) => <SceneBackdrop quiet={quiet} moment={0} />} />
      {(['wave', 'reeded', 'frosted'] as const).map((glass) => (
        <Launch key={glass} backdrop={(quiet) => <GlassBackdrop glass={glass} quiet={quiet} />} />
      ))}
    </div>
  )
})
