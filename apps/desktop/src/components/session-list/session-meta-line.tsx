import { CornerDownRight, GitBranch, GitFork } from 'lucide-react'
import type { KeyboardEvent, MouseEvent } from 'react'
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
        <button
          type="button"
          aria-expanded={childrenExpanded ?? false}
          onClick={toggle}
          onKeyDown={(event) => event.stopPropagation()}
          className="flex shrink-0 items-center gap-0.5 rounded-sm px-1 tabular-nums hover:bg-sidebar-row-hover hover:text-sidebar-foreground aria-expanded:bg-sidebar-row-current aria-expanded:text-sidebar-foreground focus-visible:ring-2 focus-visible:ring-sidebar-ring focus-visible:outline-none"
        >
          <CornerDownRight aria-hidden="true" className="size-3" />
          {childCount}
          <span className="sr-only">{childCount === 1 ? 'child session' : 'child sessions'}</span>
        </button>
      )}
      <span className="ml-auto flex shrink-0 items-center gap-1.5">
        <span className="whitespace-nowrap">{model}</span>
        <ProviderMark provider={provider} />
      </span>
    </div>
  )
}
