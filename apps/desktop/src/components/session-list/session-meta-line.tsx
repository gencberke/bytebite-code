import { ArrowCurvedRightIcon } from '@/components/ui/icons'
import type { KeyboardEvent, MouseEvent } from 'react'
import { Button } from '@/components/ui/button'
import { ProviderMark } from './provider-mark'
import type { SessionRowView } from './session-list-view'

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

type SessionMetaLineProps = {
  session: Pick<SessionRowView, 'childCount' | 'model' | 'preview' | 'provider'>
  childrenExpanded?: boolean
  onToggleChildren?: () => void
}

/**
 * The activity card's last two lines: the opening of the latest Turn, cut on its second line by
 * what runs it: child sessions, the harness mark and the model. The cluster floats on the second
 * line, so the text takes the whole first line and wraps around it; a short preview leaves the
 * cluster alone at the second line's end.
 */
export function SessionMetaLine({ session, childrenExpanded, onToggleChildren }: SessionMetaLineProps) {
  const { childCount, model, preview, provider } = session
  const cluster = (
    <span className="flex h-lh items-center gap-2 text-sidebar-secondary-foreground">
      {childCount > 0 && (
        <ChildSessionsToggle count={childCount} expanded={childrenExpanded} onToggle={onToggleChildren} />
      )}
      <span className="flex shrink-0 items-center gap-1">
        <ProviderMark provider={provider} />
        {model ? <span className="whitespace-nowrap">{model}</span> : null}
      </span>
    </span>
  )

  if (!preview) return <div className="flex justify-end text-xs leading-tight">{cluster}</div>
  return (
    // The clamp holds one block with the floats in it, so the cluster shortens the second line
    // and the clamp's ellipsis lands just before it. A cluster wide enough to leave the second
    // line no text would let the clamp count a third; the height keeps the card at two lines.
    <div className="text-clamp-2 text-xs leading-tight">
      <p>
        <span aria-hidden="true" className="float-right h-lh w-0" />
        <span className="float-right clear-right pl-2">{cluster}</span>
        <span className="text-muted-foreground">{preview}</span>
      </p>
    </div>
  )
}
