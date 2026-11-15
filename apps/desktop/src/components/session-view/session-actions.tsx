import { Ellipsis, GitFork, PanelRight } from 'lucide-react'
import type { ReactNode } from 'react'
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'

type SessionActionsProps = {
  changesOpen?: boolean
  /** Absent while the changes panel is not available. */
  onChangesOpenChange?: (open: boolean) => void
  /** Absent when the provider instance cannot fork. */
  onFork?: () => void
  /** The items of the "More" menu. The sidebar row's context menu repeats them. */
  moreMenu?: ReactNode
}

/**
 * The session's actions on the right of the titlebar. The session view has no title:
 * the title lives only in the sidebar (orca-screens.md, answers 3 and 3a).
 */
export function SessionActions({ changesOpen, onChangesOpenChange, onFork, moreMenu }: SessionActionsProps) {
  return (
    <div data-slot="session-actions" className="flex items-center gap-0.5 text-muted-foreground">
      {onFork ? (
        <IconButton label="Fork session" onClick={onFork}>
          <GitFork />
        </IconButton>
      ) : null}
      {onChangesOpenChange ? (
        <IconButton
          label={changesOpen ? 'Hide changes' : 'Show changes'}
          hint={<ShortcutHint id="toggle-changes" />}
          aria-pressed={changesOpen}
          onClick={() => onChangesOpenChange(!changesOpen)}
        >
          <PanelRight />
        </IconButton>
      ) : null}
      {moreMenu ? (
        <DropdownMenu modal={false}>
          <DropdownMenuTrigger asChild>
            <IconButton label="More actions">
              <Ellipsis />
            </IconButton>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="min-w-52">
            {moreMenu}
          </DropdownMenuContent>
        </DropdownMenu>
      ) : null}
    </div>
  )
}
