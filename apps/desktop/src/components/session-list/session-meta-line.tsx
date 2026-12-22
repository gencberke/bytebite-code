import { ArrowCurvedRightIcon, TerminalIcon } from '@/components/ui/icons'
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

export function commandDescription(commands?: readonly string[]) {
  return commands?.length
    ? `${commands.length} background command${commands.length === 1 ? '' : 's'} running`
    : undefined
}

export function BackgroundCommands({ commands }: { commands?: readonly string[] }) {
  if (!commands?.length) return null
  return (
    <span
      data-slot="background-commands"
      title={commands.join('\n')}
      className="inline-flex shrink-0 items-center gap-0.5 text-xs tabular-nums text-sidebar-secondary-foreground"
    >
      <TerminalIcon aria-hidden="true" className="size-3.5" />
      {commands.length}
    </span>
  )
}

type SessionMetaLineProps = {
  session: Pick<SessionRowView, 'childCount' | 'backgroundCommands' | 'preview' | 'provider'>
  childrenExpanded?: boolean
  onToggleChildren?: () => void
}

/**
 * The last line of an activity card: the latest Turn, shortened from the right by what runs it
 * (child sessions, the harness mark). The branch or worktree sits beside the Project above.
 */
export function SessionMetaLine({ session, childrenExpanded, onToggleChildren }: SessionMetaLineProps) {
  const { childCount, preview, provider } = session
  return (
    <div className="flex min-w-0 items-center gap-2 text-xs">
      {preview ? <p className="min-w-0 flex-1 text-fade text-muted-foreground">{preview}</p> : null}
      <span className="ml-auto flex shrink-0 items-center gap-1.5 text-sidebar-secondary-foreground">
        {childCount > 0 && (
          <ChildSessionsToggle count={childCount} expanded={childrenExpanded} onToggle={onToggleChildren} />
        )}
        <BackgroundCommands commands={session.backgroundCommands} />
        <ProviderMark provider={provider} />
      </span>
    </div>
  )
}
