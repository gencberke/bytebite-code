import { SettingsIcon } from '@/components/ui/icons'
import { createContext, useContext, type ComponentProps, type ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { cn } from '@/lib/class-names'

type StatusBarProps = {
  onOpenSettings?: () => void
  /** Icons right after Settings, at the left: provider updates. */
  leading?: ReactNode
  /** The readouts at the right, icon only: usage, resources, Keep computer awake. */
  children?: ReactNode
}

/**
 * The sidebar's foot, on the chrome, after Capy's sidebar footer: one row of icons. Settings
 * leads at the left, followed by provider updates when there are any; the readouts sit at the right and name their state in the tooltip. With
 * the sidebar hidden it runs along the bottom of the window.
 */
export function StatusBar({ onOpenSettings, leading, children }: StatusBarProps) {
  return (
    <footer
      data-slot="status-bar"
      className="flex h-bar shrink-0 items-center gap-0.5 px-2 text-sidebar-secondary-foreground"
    >
      {onOpenSettings ? (
        <StatusBarIcon label="Settings" hint={<ShortcutHint id="open-settings" />} onClick={onOpenSettings}>
          <SettingsIcon />
        </StatusBarIcon>
      ) : null}
      {leading}
      <div className="ml-auto flex items-center gap-0.5">{children}</div>
    </footer>
  )
}

/**
 * Where the readouts sit: along the status bar, or stacked on the floating sidebar's rail
 * (`RailStatus`), where they take the rail's step and open to its right like its other icons.
 */
const StatusPlacement = createContext<'bar' | 'rail'>('bar')
export const StatusPlacementProvider = StatusPlacement.Provider

/** Where a readout's menu opens: above the bar, aligned as given, or to the rail's right. */
export function useStatusMenuPlacement(barAlign: 'start' | 'end') {
  return useContext(StatusPlacement) === 'rail'
    ? ({ side: 'right', align: 'end' } as const)
    : ({ side: 'top', align: barAlign } as const)
}

/** An icon in the status bar: the 24 px step, brightening on hover and while its menu is open. */
export function StatusBarIcon({ className, ...props }: ComponentProps<typeof IconButton>) {
  const rail = useContext(StatusPlacement) === 'rail'
  return (
    <IconButton
      size={rail ? 'sm' : 'xs'}
      side={rail ? 'right' : 'top'}
      className={cn(
        'hover:text-sidebar-foreground data-[state=open]:bg-sidebar-row-hover data-[state=open]:text-sidebar-foreground',
        className
      )}
      {...props}
    />
  )
}
