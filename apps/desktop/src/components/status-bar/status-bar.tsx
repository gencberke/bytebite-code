import { SettingsIcon } from '@/components/ui/icons'
import type { ComponentProps, ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { cn } from '@/lib/class-names'

type StatusBarProps = {
  onOpenSettings?: () => void
  /** Icons right after Settings, at the left: provider updates. */
  leading?: ReactNode
  /** The readouts, icon only: usage, resources, Keep computer awake. */
  children?: ReactNode
}

/**
 * The sidebar splits controls and readouts. In the main panel they stay together at the left.
 * A centered 46rem composer leaves room for the five icons and a gap at 65rem.
 * Below that width the icons stack beside the conversation.
 */
export function StatusBar({ onOpenSettings, leading, children }: StatusBarProps) {
  return (
    <footer
      data-slot="status-bar"
      className={cn(
        'flex h-bar shrink-0 items-center gap-0.5 px-2 text-sidebar-secondary-foreground',
        '@min-[65rem]/panel:absolute @min-[65rem]/panel:bottom-2 @min-[65rem]/panel:left-0',
        '@max-[65rem]/panel:order-first @max-[65rem]/panel:h-auto @max-[65rem]/panel:flex-col @max-[65rem]/panel:self-end @max-[65rem]/panel:pb-3'
      )}
    >
      {onOpenSettings ? (
        <StatusBarIcon label="Settings" hint={<ShortcutHint id="open-settings" />} onClick={onOpenSettings}>
          <SettingsIcon />
        </StatusBarIcon>
      ) : null}
      {leading}
      <div className="ml-auto flex items-center gap-0.5 @min-[0px]/panel:contents">{children}</div>
    </footer>
  )
}

/** An icon in the status bar: the 24 px step, brightening on hover and while its menu is open. */
export function StatusBarIcon({ className, ...props }: ComponentProps<typeof IconButton>) {
  return (
    <IconButton
      size="xs"
      side="top"
      className={cn(
        'hover:text-sidebar-foreground data-[state=open]:bg-sidebar-row-hover data-[state=open]:text-sidebar-foreground',
        className
      )}
      {...props}
    />
  )
}
