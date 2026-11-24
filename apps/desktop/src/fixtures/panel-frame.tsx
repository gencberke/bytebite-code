import type { ReactNode } from 'react'
import { cn } from '@/lib/class-names'

const widths = { 320: 'w-80', 480: 'w-120', 800: 'w-200' } as const

/**
 * The side panel in a fixture: the inset panel's tone at one of the panel's widths, the
 * narrowest (320), the default (480) and a wide one (800). Its edge only marks the frame.
 */
export function PanelFrame({ width, children }: { width: keyof typeof widths; children: ReactNode }) {
  return (
    <div
      // ui-check-ignore box: the fixture's frame, standing for the inset panel's edge.
      className={cn('flex h-160 flex-col overflow-hidden rounded-xl border bg-panel text-foreground', widths[width])}
    >
      {children}
    </div>
  )
}
