import { ArrowCurvedRightIcon } from '@/components/ui/icons'
import type { KeyboardEvent, MouseEvent } from 'react'
import { Button } from '@/components/ui/button'

type ChildSessionsToggleProps = {
  count: number
  expanded?: boolean
  onToggle?: () => void
}

/** The child-session count of a row or card; pressing it folds or unfolds the children. */
export function ChildSessionsToggle({ count, expanded, onToggle }: ChildSessionsToggleProps) {
  const toggle = (event: MouseEvent | KeyboardEvent) => {
    // The row itself is selectable; toggling children must not also select it.
    event.stopPropagation()
    onToggle?.()
  }
  return (
    <Button
      variant="ghost"
      size="2xs"
      aria-expanded={expanded ?? false}
      onClick={toggle}
      onKeyDown={(event) => event.stopPropagation()}
      // Taller than the line it sits in, without making the line taller. A transparent edge
      // grows the hit area to the control-xs step; the pill keeps its look.
      className="relative -my-0.5 shrink-0 gap-0.5 px-1 text-xs font-normal tabular-nums before:absolute before:inset-x-0 before:top-1/2 before:h-control-xs before:-translate-y-1/2 hover:text-sidebar-foreground aria-expanded:bg-accent aria-expanded:text-sidebar-foreground"
    >
      <ArrowCurvedRightIcon aria-hidden="true" />
      {count}
      <span className="sr-only">{count === 1 ? 'child session' : 'child sessions'}</span>
    </Button>
  )
}
