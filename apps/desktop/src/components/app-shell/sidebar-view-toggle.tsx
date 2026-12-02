import { FilterIcon } from '@/components/ui/icons'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuLabel,
  ContextMenuRadioGroup,
  ContextMenuRadioItem,
  ContextMenuTrigger
} from '@/components/ui/context-menu'
import { IconButton } from '@/components/ui/icon-button'

export type SidebarView = 'projects' | 'activity'
/** How Activity orders Sessions: Needs you, Working and Recent; or Working, then date groups. */
export type ActivityOrder = 'attention' | 'last-activity'

export const activityOrders: { value: ActivityOrder; label: string }[] = [
  { value: 'attention', label: 'By attention' },
  { value: 'last-activity', label: 'By last activity' }
]

type SidebarViewToggleProps = {
  view: SidebarView
  /** Absent while Activity view is not connected: the toggle holds its place and says so. */
  onViewChange?: (view: SidebarView) => void
  activityOrder?: ActivityOrder
  /** Right-click chooses the order; choosing one also shows Activity in it. */
  onActivityOrderChange?: (order: ActivityOrder) => void
}

/**
 * Switches the session list between Projects view and Activity view. Pressed is Activity: the
 * list then follows what happened last instead of the project groups. Right-click chooses how
 * Activity orders its Sessions.
 */
export function SidebarViewToggle({
  view,
  onViewChange,
  activityOrder = 'attention',
  onActivityOrderChange
}: SidebarViewToggleProps) {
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
      aria-pressed={activity}
      onClick={() => onViewChange(activity ? 'projects' : 'activity')}
      className="text-sidebar-secondary-foreground"
    >
      <FilterIcon />
    </IconButton>
  )
  if (!onActivityOrderChange) return toggle
  return (
    <ContextMenu modal={false}>
      <ContextMenuTrigger asChild>{toggle}</ContextMenuTrigger>
      <ContextMenuContent className="min-w-44">
        <ContextMenuLabel>Activity order</ContextMenuLabel>
        <ContextMenuRadioGroup
          value={activityOrder}
          onValueChange={(value) => onActivityOrderChange(value as ActivityOrder)}
        >
          {activityOrders.map((order) => (
            <ContextMenuRadioItem key={order.value} value={order.value}>
              {order.label}
            </ContextMenuRadioItem>
          ))}
        </ContextMenuRadioGroup>
      </ContextMenuContent>
    </ContextMenu>
  )
}
