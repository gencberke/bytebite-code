import { Settings } from 'lucide-react'
import type { ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'

type StatusBarProps = {
  onOpenSettings?: () => void
  /** Left of the bar, after the settings button: the resource indicator (orca-screens.md, answer 15). */
  children?: ReactNode
  /** Right of the bar: the working-session count and Keep computer awake. */
  trailing?: ReactNode
}

/** A thin bar along the bottom of the window. */
export function StatusBar({ onOpenSettings, children, trailing }: StatusBarProps) {
  return (
    <footer
      data-slot="status-bar"
      className="flex h-7 shrink-0 items-center gap-1 border-t border-sidebar-border bg-sidebar px-1.5 text-2xs text-sidebar-secondary-foreground"
    >
      {onOpenSettings ? (
        <Tooltip>
          <TooltipTrigger asChild>
            <Button variant="ghost" size="icon-xs" aria-label="Settings" onClick={onOpenSettings}>
              <Settings />
            </Button>
          </TooltipTrigger>
          <TooltipContent side="top" sideOffset={4}>
            Settings
            <ShortcutHint id="open-settings" className="ml-2" />
          </TooltipContent>
        </Tooltip>
      ) : null}
      {children}
      <div className="ml-auto flex items-center gap-1">{trailing}</div>
    </footer>
  )
}
