import { CornerDownRight, GitBranch, GitFork } from 'lucide-react'
import type { KeyboardEvent, MouseEvent } from 'react'
import { Button } from '@/components/ui/button'
import { ProviderMark } from './provider-mark'
import type { SessionRowView } from './session-list-view'

type SessionMetaLineProps = {
  session: Pick<SessionRowView, 'branch' | 'childCount' | 'model' | 'provider'>
  childrenExpanded?: boolean
  onToggleChildren?: () => void
}

/** Branch, child sessions, model and provider: the last line of a session row or card. */
export function SessionMetaLine({ session, childrenExpanded, onToggleChildren }: SessionMetaLineProps) {
  const { branch, childCount, model, provider } = session
  const BranchIcon = branch?.kind === 'worktree' ? GitFork : GitBranch

  const toggle = (event: MouseEvent | KeyboardEvent) => {
    // The row itself is selectable; toggling children must not also select it.
    event.stopPropagation()
    onToggleChildren?.()
  }

  return (
    <div className="flex min-w-0 items-center gap-2 text-xs text-sidebar-secondary-foreground">
      {branch && (
        <span className="flex min-w-0 items-center gap-1">
          <BranchIcon aria-hidden="true" className="size-3.5 shrink-0" />
          <span className="sr-only">{branch.kind === 'worktree' ? 'Worktree' : 'Branch'}</span>
          <span className="truncate">{branch.name}</span>
        </span>
      )}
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
      <span className="ml-auto flex shrink-0 items-center gap-1.5">
        <span className="whitespace-nowrap">{model}</span>
        <ProviderMark provider={provider} />
      </span>
    </div>
  )
}
