import { CornerDownRight, GitFork } from 'lucide-react'
import type { KeyboardEvent, MouseEvent } from 'react'
import { Button } from '@/components/ui/button'
import { ProviderMark } from './provider-mark'
import type { SessionRowView } from './session-list-view'

type SessionMetaLineProps = {
  session: Pick<SessionRowView, 'branch' | 'childCount' | 'model' | 'preview' | 'provider'>
  childrenExpanded?: boolean
  onToggleChildren?: () => void
}

/**
 * The last line of a session row or card: the latest turn, shortened from the right by what runs
 * it (child sessions, a worktree, the model and its provider's mark). A plain branch is not shown;
 * a worktree is, as its mark, because the Session then works in its own checkout.
 */
export function SessionMetaLine({ session, childrenExpanded, onToggleChildren }: SessionMetaLineProps) {
  const { branch, childCount, model, preview, provider } = session

  const toggle = (event: MouseEvent | KeyboardEvent) => {
    // The row itself is selectable; toggling children must not also select it.
    event.stopPropagation()
    onToggleChildren?.()
  }

  return (
    <div className="flex min-w-0 items-center gap-2 text-xs">
      {/* Without a latest turn (the engine has none yet), what runs the Session leads the line. */}
      {preview ? <p className="min-w-0 flex-1 truncate text-muted-foreground">{preview}</p> : null}
      <span className="flex shrink-0 items-center gap-1.5 text-sidebar-secondary-foreground">
        {childCount > 0 && (
          <Button
            variant="ghost"
            size="2xs"
            aria-expanded={childrenExpanded ?? false}
            onClick={toggle}
            onKeyDown={(event) => event.stopPropagation()}
            // Taller than the line it sits in, without making the line taller. A transparent edge
            // grows the hit area to the control-xs step; the pill keeps its look.
            className="relative -my-0.5 gap-0.5 px-1 font-normal tabular-nums before:absolute before:inset-x-0 before:top-1/2 before:h-control-xs before:-translate-y-1/2 hover:text-sidebar-foreground aria-expanded:bg-accent aria-expanded:text-sidebar-foreground"
          >
            <CornerDownRight aria-hidden="true" />
            {childCount}
            <span className="sr-only">{childCount === 1 ? 'child session' : 'child sessions'}</span>
          </Button>
        )}
        {branch?.kind === 'worktree' && (
          <span title={`Worktree ${branch.name}`} className="flex items-center">
            <GitFork aria-hidden="true" className="size-3.5" />
            <span className="sr-only">Worktree {branch.name}</span>
          </span>
        )}
        <span className="whitespace-nowrap">{model}</span>
        <ProviderMark provider={provider} />
      </span>
    </div>
  )
}
