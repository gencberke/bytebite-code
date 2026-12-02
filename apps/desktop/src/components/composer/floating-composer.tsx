// Design (pending proposal, GEN-289; not approved, not wired into the app): the composer of the
// floating layout. The real composer stays `composer.tsx`; this only arranges it.
import { useRef, type ComponentProps, type ReactNode } from 'react'
import { Composer } from './composer'
import { useCompactRow } from './use-compact-row'

type FloatingComposerProps = Omit<
  ComponentProps<typeof Composer>,
  'barControls' | 'leadingControls' | 'trailingControls' | 'className'
> & {
  /** The model chip inside the bar, before Send (`ModelOptionsPicker`). */
  model: ReactNode
  /** How the agent works, on the line under the bar at its end (`RuntimeModePicker`). */
  workMode?: ReactNode
  /** How full the context is, after the work mode (`ContextUsageRing` with its percentage). */
  context?: ReactNode
}

/**
 * One bar after the owner's reference (GEN-289): Attach, the draft, then the model chip and the
 * round Send or Stop, all inside the bar; under it one faint line holds the Session's place
 * (workspace and checkout) at its start, and the work mode and context ring at its end. It is
 * today's `Composer` with the model moved into the bar, so its keys, the `/` menu, attachments,
 * skills and reasons behave as they do now. The bar keeps the message bar's geometry: 46px at
 * one line, a 23px radius concentric with the 36px round actions. While the draft is too narrow
 * for the chip's label, the chip drops to its provider mark, as the chips under the bar do.
 * The floating frame gives it a frosted fill (main.css, slice B).
 */
export function FloatingComposer({ model, workMode, context, ...composer }: FloatingComposerProps) {
  const modelRow = useRef<HTMLDivElement>(null)
  const compact = useCompactRow(modelRow, 'model')
  return (
    <div data-slot="floating-composer" className="flex min-w-0 flex-col">
      <Composer
        {...composer}
        leadingControls={workMode}
        trailingControls={context}
        barControls={
          // The chip sits centered on the bar's bottom row, beside Send, at any draft height.
          <div
            ref={modelRow}
            data-slot="composer-bar-model"
            data-compact={compact || undefined}
            className="flex h-control-lg min-w-0 shrink items-center"
          >
            <div className="composer-track">{model}</div>
          </div>
        }
      />
    </div>
  )
}
