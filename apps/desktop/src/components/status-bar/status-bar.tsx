import { Settings } from 'lucide-react'
import type { ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'

type StatusBarProps = {
  onOpenSettings?: () => void
  /** Left of the bar, after the settings button: the resource indicator (orca-screens.md, answer 15). */
  children?: ReactNode
  /** Right of the bar: the working-session count and Keep computer awake. */
  trailing?: ReactNode
}

/** A thin bar along the bottom of the window. Its controls take the 20 px step. */
export function StatusBar({ onOpenSettings, children, trailing }: StatusBarProps) {
  return (
    <footer
      data-slot="status-bar"
      className="flex h-bar-sm shrink-0 items-center gap-1 border-t border-sidebar-border bg-sidebar px-1.5 text-2xs text-sidebar-secondary-foreground"
    >
      {onOpenSettings ? (
        <IconButton
          size="2xs"
          side="top"
          label="Settings"
          hint={<ShortcutHint id="open-settings" />}
          onClick={onOpenSettings}
          className="hover:text-sidebar-foreground"
        >
          <Settings />
        </IconButton>
      ) : null}
      {children}
      <div className="ml-auto flex items-center gap-1">{trailing}</div>
    </footer>
  )
}
