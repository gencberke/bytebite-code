import { useState } from 'react'
import { defaultActivityGrouping, type ActivityGrouping } from '@/lib/activity-grouping'
import { FilterIcon } from '@/components/ui/icons'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuLabel,
  ContextMenuCheckboxItem,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuTrigger
} from '@/components/ui/context-menu'
import { IconButton } from '@/components/ui/icon-button'

export type SidebarView = 'projects' | 'activity'

const groupings = [
  { key: 'attention', label: 'Attention' },
  { key: 'lastActivity', label: 'Last activity' }
] as const

type SidebarViewToggleProps = {
  view: SidebarView
  /** Absent while Activity view is not connected: the toggle holds its place and says so. */
  onViewChange?: (view: SidebarView) => void
  activityGrouping?: ActivityGrouping
  /** Right-click changes the grouping and shows Activity. */
  onActivityGroupingChange?: (grouping: ActivityGrouping) => void
}

/**
 * Switches the session list between Projects view and Activity view. Pressed is Activity: the
 * list then follows what happened last instead of the project groups. Right-click chooses how
 * Activity orders its Sessions.
 */
export function SidebarViewToggle({
  view,
  onViewChange,
  activityGrouping = defaultActivityGrouping,
  onActivityGroupingChange
}: SidebarViewToggleProps) {
  const [overlay, setOverlay] = useState<'hint' | 'menu' | null>(null)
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
  const toggle = (
    <IconButton
      label="Activity view"
      hint={<ShortcutHint id={activity ? 'projects-view' : 'activity-view'} />}
      tooltipOpen={overlay === 'hint'}
      onTooltipOpenChange={(open) => {
        setOverlay((current) => (current === 'menu' ? current : open ? 'hint' : null))
      }}
      aria-pressed={activity}
      onClick={() => onViewChange(activity ? 'projects' : 'activity')}
      className="text-sidebar-secondary-foreground"
    >
      <FilterIcon />
    </IconButton>
  )
  if (!onActivityGroupingChange) return toggle
  return (
    <ContextMenu modal={false} onOpenChange={(open) => setOverlay(open ? 'menu' : null)}>
      <ContextMenuTrigger asChild>{toggle}</ContextMenuTrigger>
      <ContextMenuContent className="min-w-44">
        <ContextMenuLabel>Group by</ContextMenuLabel>
        {groupings.map(({ key, label }) => (
          <ContextMenuCheckboxItem
            key={key}
            checked={activityGrouping[key]}
            onSelect={(event) => event.preventDefault()}
            onCheckedChange={(checked) => onActivityGroupingChange({ ...activityGrouping, [key]: checked })}
          >
            {label}
          </ContextMenuCheckboxItem>
        ))}
        <ContextMenuSeparator />
        <ContextMenuItem
          disabled={groupings.every(({ key }) => activityGrouping[key] === defaultActivityGrouping[key])}
          onSelect={() => onActivityGroupingChange(defaultActivityGrouping)}
        >
          Reset filters
        </ContextMenuItem>
      </ContextMenuContent>
    </ContextMenu>
  )
}
