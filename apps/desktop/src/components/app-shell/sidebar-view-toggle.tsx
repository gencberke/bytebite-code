import { FilterIcon } from '@/components/ui/icons'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { IconButton } from '@/components/ui/icon-button'

export type SidebarView = 'projects' | 'activity'

type SidebarViewToggleProps = {
  view: SidebarView
  /** Absent while Activity view is not connected: the toggle holds its place and says so. */
  onViewChange?: (view: SidebarView) => void
}

/**
 * Switches the session list between Projects view and Activity view. Pressed is Activity: the
 * list then follows what happened last instead of the project groups.
 */
export function SidebarViewToggle({ view, onViewChange }: SidebarViewToggleProps) {
  const activity = view === 'activity'
  if (!onViewChange)
    return (
      <IconButton
        label="Activity view"
        tooltip="Activity view is not available yet"
        aria-disabled
        className="text-sidebar-secondary-foreground opacity-50 hover:bg-transparent active:scale-100"
      >
        <FilterIcon />
      </IconButton>
    )
  return (
    <IconButton
      label="Activity view"
      hint={<ShortcutHint id={activity ? 'projects-view' : 'activity-view'} />}
      aria-pressed={activity}
      onClick={() => onViewChange(activity ? 'projects' : 'activity')}
      className="text-sidebar-secondary-foreground"
    >
      <FilterIcon />
    </IconButton>
  )
}
