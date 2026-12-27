import { useState, type ReactNode } from 'react'
import { defaultActivityGrouping, type ActivityGrouping } from '@/lib/activity-grouping'
import { defaultFilters, type FilterPreferences } from '@/lib/activity-filters'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { PlusIcon, SettingsSliderIcon } from '@/components/ui/icons'
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuCheckboxItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuItem
} from '@/components/ui/dropdown-menu'
import { filterLabels } from './activity-filter-bar'
import { cn } from '@/lib/class-names'

export type SidebarView = 'projects' | 'activity'

type SidebarViewToggleProps = {
  view: SidebarView
  onViewChange?: (view: SidebarView) => void
  activityGrouping?: ActivityGrouping
  onActivityGroupingChange?: (grouping: ActivityGrouping) => void
  preferences?: FilterPreferences
  onPreferences?: (value: FilterPreferences) => void
  /** Shown beside the tabs in Projects, where Activity has its settings. */
  onAddProject?: () => void
  children?: ReactNode
}

export function SidebarViewToggle({
  view,
  onViewChange,
  activityGrouping = defaultActivityGrouping,
  onActivityGroupingChange,
  preferences = defaultFilters,
  onPreferences,
  onAddProject,
  children
}: SidebarViewToggleProps) {
  const [open, setOpen] = useState(false)
  if (!onViewChange) return children
  const { pinned } = preferences
  return (
    <div className="flex shrink-0 flex-col gap-1 px-2 pb-2">
      <div className="flex items-center gap-4 pl-2 pr-1 text-sidebar-secondary-foreground">
        {(['projects', 'activity'] as const).map((key) => {
          const label = key === 'projects' ? 'Projects' : 'Activity'
          return (
            <Button
              key={key}
              variant="ghost"
              aria-label={label + ' view'}
              aria-pressed={view === key}
              onClick={() => onViewChange(key)}
              onContextMenu={(event) => {
                if (key === 'activity' && view === key && onActivityGroupingChange) {
                  event.preventDefault()
                  setOpen(true)
                }
              }}
              className={cn(
                'relative rounded-none px-0 hover:bg-transparent aria-pressed:bg-transparent',
                view === key && 'text-sidebar-foreground'
              )}
            >
              {label}
              {view === key && <span className="absolute inset-x-0 bottom-0 h-0.5 rounded-full bg-current" />}
            </Button>
          )
        })}
        {view === 'projects' && onAddProject && (
          <IconButton size="sm" label="Add project" className="ml-auto" onClick={onAddProject}>
            <PlusIcon />
          </IconButton>
        )}
        {view === 'activity' && onActivityGroupingChange && (
          <DropdownMenu open={open} onOpenChange={setOpen} modal={false}>
            <DropdownMenuTrigger asChild>
              <Button className="ml-auto" variant="ghost" size="icon-sm" aria-label="Activity settings">
                <SettingsSliderIcon />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-52">
              <DropdownMenuLabel>Group by</DropdownMenuLabel>
              {(['attention', 'lastActivity'] as const).map((key) => (
                <DropdownMenuCheckboxItem
                  key={key}
                  checked={activityGrouping[key]}
                  onSelect={(e) => e.preventDefault()}
                  onCheckedChange={(value) => onActivityGroupingChange({ ...activityGrouping, [key]: value })}
                >
                  {key === 'attention' ? 'Attention' : 'Last activity'}
                </DropdownMenuCheckboxItem>
              ))}
              {onPreferences && (
                <>
                  <DropdownMenuSeparator />
                  <DropdownMenuLabel>Show in filter bar (up to 2)</DropdownMenuLabel>
                  {(['environment', 'status', 'project', 'provider', 'read'] as const).map((key) => (
                    <DropdownMenuCheckboxItem
                      key={key}
                      checked={pinned.includes(key)}
                      disabled={pinned.length >= 2 && !pinned.includes(key)}
                      onSelect={(e) => e.preventDefault()}
                      onCheckedChange={(value) =>
                        onPreferences({
                          ...preferences,
                          pinned: value ? [...pinned, key] : pinned.filter((k) => k !== key)
                        })
                      }
                    >
                      {filterLabels[key]}
                    </DropdownMenuCheckboxItem>
                  ))}
                </>
              )}
              <DropdownMenuSeparator />
              <DropdownMenuItem
                onSelect={() => {
                  onPreferences?.(defaultFilters)
                  onActivityGroupingChange(defaultActivityGrouping)
                }}
              >
                Reset to defaults
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        )}
      </div>
      {children}
    </div>
  )
}
