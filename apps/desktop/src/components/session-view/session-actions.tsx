import { Ellipsis, GitFork, PanelRight } from 'lucide-react'
import type { ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import type { ShortcutId } from '@/lib/shortcuts'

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
        <TitlebarButton label="Fork session" onClick={onFork}>
          <GitFork />
        </TitlebarButton>
      ) : null}
      {onChangesOpenChange ? (
        <TitlebarButton label={changesOpen ? 'Hide changes' : 'Show changes'} pressed={changesOpen} shortcut="toggle-changes" onClick={() => onChangesOpenChange(!changesOpen)}>
          <PanelRight />
        </TitlebarButton>
      ) : null}
      {moreMenu ? (
        <DropdownMenu modal={false}>
          <Tooltip>
            <TooltipTrigger asChild>
              <DropdownMenuTrigger asChild>
                <Button variant="ghost" size="icon-sm" aria-label="More actions" className="size-7">
                  <Ellipsis />
                </Button>
              </DropdownMenuTrigger>
            </TooltipTrigger>
            <TooltipContent side="bottom" sideOffset={4}>
              More actions
            </TooltipContent>
          </Tooltip>
          <DropdownMenuContent align="end" className="min-w-52">
            {moreMenu}
          </DropdownMenuContent>
        </DropdownMenu>
      ) : null}
    </div>
  )
}

function TitlebarButton({ label, pressed, shortcut, onClick, children }: { label: string; pressed?: boolean; shortcut?: ShortcutId; onClick: () => void; children: ReactNode }) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label={label}
          aria-pressed={pressed}
          onClick={onClick}
          className="size-7 aria-pressed:bg-accent aria-pressed:text-accent-foreground"
        >
          {children}
        </Button>
      </TooltipTrigger>
      <TooltipContent side="bottom" sideOffset={4}>
        {label}
        {shortcut ? <ShortcutHint id={shortcut} className="ml-2" /> : null}
      </TooltipContent>
    </Tooltip>
  )
}
