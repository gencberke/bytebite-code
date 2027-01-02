import { useState } from 'react'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import { ListFilterIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'
import { ActivitySettingsItems, type ActivitySettings } from './activity-settings-menu'

export type SidebarView = 'projects' | 'activity'

type SidebarViewToggleProps = {
  view: SidebarView
  onViewChange: (view: SidebarView) => void
  /** Absent on a phone, whose Activity has one fixed arrangement: the button only switches. */
  settings?: ActivitySettings
  /** Fixtures only. */
  defaultOpen?: boolean
}

/**
 * Beside search: a press switches between Projects and Activity, and stays pressed while Activity
 * shows. A right-click, or the down arrow, opens the view's options. The button counts the filters
 * in use, since they hide Sessions.
 */
export function SidebarViewToggle({ view, onViewChange, settings, defaultOpen = false }: SidebarViewToggleProps) {
  const [open, setOpen] = useState(defaultOpen)
  const activity = view === 'activity'
  const toggle = () => onViewChange(activity ? 'projects' : 'activity')
  const filters = activity && settings ? Object.keys(settings.filters).length : 0
  const button = {
    label: 'Activity view',
    tooltip: activity ? 'Show projects' : 'Show activity',
    hint: settings && 'Right-click for options',
    'aria-pressed': activity,
    'aria-description': filters ? `${filters} ${filters === 1 ? 'filter' : 'filters'}` : undefined,
    onClick: toggle,
    className: cn(
      'text-sidebar-secondary-foreground',
      filters > 0 && 'w-auto gap-1 px-1.5 text-xs font-normal tabular-nums'
    ),
    children: (
      <>
        <ListFilterIcon />
        {filters || null}
      </>
    )
  }
  if (!settings) return <IconButton {...button} />

  return (
    <DropdownMenu open={open} onOpenChange={setOpen} modal={false}>
      <DropdownMenuTrigger
        asChild
        // The menu would open on a press, which switches the view here.
        onPointerDown={(event) => event.preventDefault()}
        onKeyDown={(event) => {
          if (event.key !== 'Enter' && event.key !== ' ') return
          event.preventDefault()
          if (!event.repeat) toggle()
        }}
        onContextMenu={(event) => {
          event.preventDefault()
          setOpen(true)
        }}
      >
        <IconButton {...button} />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-60">
        <DropdownMenuLabel>View</DropdownMenuLabel>
        <DropdownMenuRadioGroup
          value={view}
          onValueChange={(value) => onViewChange(value === 'activity' ? 'activity' : 'projects')}
        >
          <DropdownMenuRadioItem value="projects">Projects</DropdownMenuRadioItem>
          <DropdownMenuRadioItem value="activity">Activity</DropdownMenuRadioItem>
        </DropdownMenuRadioGroup>
        <DropdownMenuSeparator />
        <ActivitySettingsItems
          {...settings}
          // Filters arrange Activity alone, so setting one shows it, as choosing a group does.
          onFiltersChange={(filters) => {
            settings.onFiltersChange(filters)
            if (!activity && Object.keys(filters).length) onViewChange('activity')
          }}
        />
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
