// Design (pending, GEN-289): one card of the floating layout's detail column.
import type { ReactNode } from 'react'
import { cn } from '@/lib/class-names'

type FloatingCardProps = {
  /** Names the card for assistive technology, and as a quiet heading when `heading` is set. */
  label: string
  /** Show the label as the card's heading, after the menu's group heading. */
  heading?: boolean
  children: ReactNode
  className?: string
}

/**
 * A small card floating on the backdrop (`surface-float`), padded 8px so `menu-item` rows sit
 * concentric inside it. The detail column stacks these, top-aligned under the window bar.
 */
export function FloatingCard({ label, heading = false, children, className }: FloatingCardProps) {
  return (
    <section aria-label={label} data-slot="floating-card" className={cn('flex flex-col p-2 surface-float', className)}>
      {heading ? <h3 className="menu-label">{label}</h3> : null}
      {children}
    </section>
  )
}
