import type { ActivityGrouping } from '@/lib/activity-grouping'
import { withFilter, type ActivityFilters, type FilterKey, type FilterOptions } from '@/lib/activity-filters'
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuPortal,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import {
  BranchIcon,
  CircleDashedIcon,
  ClockIcon,
  CodeSquareSlashIcon,
  FolderIcon,
  MailIcon,
  SettingsSliderIcon,
  XIcon
} from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { sessionStateLabel } from '@/components/session-list/session-list-view'

/** The device has its own control above the list. */
type MenuFilter = Exclude<FilterKey, 'environment'>
const fields: { key: MenuFilter; label: string; icon: typeof FolderIcon }[] = [
  { key: 'status', label: 'Status', icon: CircleDashedIcon },
  { key: 'project', label: 'Project', icon: FolderIcon },
  { key: 'provider', label: 'Provider', icon: CodeSquareSlashIcon },
  { key: 'read', label: 'Read status', icon: MailIcon },
  { key: 'worktree', label: 'Worktree', icon: BranchIcon },
  { key: 'date', label: 'Last activity', icon: ClockIcon }
]
const fixed: FilterOptions = {
  status: [
    { id: 'attention', label: 'Needs you' },
    // Needs you covers approvals, questions, errors, limits and held queues.
    ...(['working', 'done', 'failed', 'idle'] as const).map((id) => ({ id, label: sessionStateLabel[id] }))
  ],
  read: [
    { id: 'unread', label: 'Unread' },
    { id: 'read', label: 'Read' }
  ],
  worktree: [
    { id: 'linked', label: 'Worktree' },
    { id: 'plain', label: 'No worktree' }
  ],
  date: [
    { id: 'today', label: 'Today' },
    { id: 'week', label: 'Last 7 days' },
    { id: 'month', label: 'Last 30 days' }
  ]
}

export type ActivitySettings = {
  grouping: ActivityGrouping
  onGroupingChange: (grouping: ActivityGrouping) => void
  filters: ActivityFilters
  options: FilterOptions
  onFiltersChange: (filters: ActivityFilters) => void
}

/** Activity's filters and groups. The button counts the filters that are set, since the menu hides them. */
export function ActivitySettingsMenu({
  open,
  onOpenChange,
  grouping,
  onGroupingChange,
  filters,
  options,
  onFiltersChange
}: ActivitySettings & { open: boolean; onOpenChange: (open: boolean) => void }) {
  const active = fields.filter(({ key }) => filters[key]).length
  return (
    <DropdownMenu open={open} onOpenChange={onOpenChange} modal={false}>
      <DropdownMenuTrigger asChild>
        <IconButton
          size="xs"
          className={cn(active && 'w-auto gap-1 px-1.5 text-xs font-normal tabular-nums')}
          variant={active ? 'secondary' : 'ghost'}
          label={active ? `Activity settings, ${active} ${active === 1 ? 'filter' : 'filters'}` : 'Activity settings'}
        >
          <SettingsSliderIcon />
          {active || null}
        </IconButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-60">
        <DropdownMenuLabel>Filter</DropdownMenuLabel>
        {fields.map(({ key, label, icon: Icon }) => {
          const values = filters[key] ?? []
          const items = fixed[key] ?? options[key] ?? []
          return (
            <DropdownMenuSub key={key}>
              <DropdownMenuSubTrigger className="[&>svg:last-child]:ml-0">
                <Icon />
                <span className="flex-1">{label}</span>
                {values.length > 0 && (
                  <span className="max-w-24 truncate text-xs text-muted-foreground">
                    {values.length > 1
                      ? values.length
                      : (items.find((item) => item.id === values[0])?.label ?? 'Unavailable')}
                  </span>
                )}
              </DropdownMenuSubTrigger>
              <DropdownMenuPortal>
                <DropdownMenuSubContent className="max-h-(--radix-dropdown-menu-content-available-height) w-52 overflow-y-auto">
                  {items.map((item) => (
                    <DropdownMenuCheckboxItem
                      key={item.id}
                      checked={values.includes(item.id)}
                      onSelect={(event) => event.preventDefault()}
                      onCheckedChange={(on) =>
                        onFiltersChange(
                          withFilter(
                            filters,
                            key,
                            !on
                              ? values.filter((id) => id !== item.id)
                              : // The periods contain each other, so one is enough.
                                key === 'date'
                                ? [item.id]
                                : [...values, item.id]
                          )
                        )
                      }
                    >
                      <span className="truncate" title={item.label}>
                        {item.label}
                      </span>
                    </DropdownMenuCheckboxItem>
                  ))}
                </DropdownMenuSubContent>
              </DropdownMenuPortal>
            </DropdownMenuSub>
          )
        })}
        {active > 0 && (
          <DropdownMenuItem onSelect={() => onFiltersChange(withFilter({}, 'environment', filters.environment ?? []))}>
            <XIcon />
            Clear filters
          </DropdownMenuItem>
        )}
        <DropdownMenuSeparator />
        <DropdownMenuLabel>Group by</DropdownMenuLabel>
        {(['attention', 'lastActivity'] as const).map((key) => (
          <DropdownMenuCheckboxItem
            key={key}
            checked={grouping[key]}
            onSelect={(event) => event.preventDefault()}
            onCheckedChange={(value) => onGroupingChange({ ...grouping, [key]: value })}
          >
            {key === 'attention' ? 'Attention' : 'Last activity'}
          </DropdownMenuCheckboxItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
