import { useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { PlusIcon } from '@/components/ui/icons'
import { ActivitySettingsMenu, type ActivitySettings } from './activity-settings-menu'

export type SidebarView = 'projects' | 'activity'

type SidebarViewToggleProps = {
  view: SidebarView
  onViewChange?: (view: SidebarView) => void
  /** Absent on a phone, whose Activity has one fixed arrangement. */
  settings?: ActivitySettings
  /** Activity's computer menu, beside its settings. */
  devices?: ReactNode
  /** Shown beside the tabs in Projects, where Activity has its settings. */
  onAddProject?: () => void
  children?: ReactNode
}

export function SidebarViewToggle({
  view,
  onViewChange,
  settings,
  devices,
  onAddProject,
  children
}: SidebarViewToggleProps) {
  const [open, setOpen] = useState(false)
  if (!onViewChange) return children
  return (
    <div className="flex shrink-0 flex-col gap-1 px-2 pb-2">
      <div className="flex h-control-sm items-center gap-3 pl-2 text-muted-foreground">
        {(['projects', 'activity'] as const).map((key) => {
          const label = key === 'projects' ? 'Projects' : 'Activity'
          return (
            <Button
              key={key}
              variant="ghost"
              size="xs"
              aria-label={label + ' view'}
              aria-pressed={view === key}
              onClick={() => onViewChange(key)}
              onContextMenu={(event) => {
                if (key === 'activity' && view === key && settings) {
                  event.preventDefault()
                  setOpen(true)
                }
              }}
              className="px-0 font-normal hover:bg-transparent hover:text-sidebar-foreground aria-pressed:bg-transparent aria-pressed:font-medium aria-pressed:text-sidebar-foreground"
            >
              {label}
            </Button>
          )
        })}
        {view === 'projects' && onAddProject && (
          <IconButton size="xs" label="Add project" className="ml-auto" onClick={onAddProject}>
            <PlusIcon />
          </IconButton>
        )}
        {view === 'activity' && (devices || settings) && (
          <span className="ml-auto flex min-w-0 items-center gap-0.5">
            {devices}
            {settings && <ActivitySettingsMenu {...settings} open={open} onOpenChange={setOpen} />}
          </span>
        )}
      </div>
      {children}
    </div>
  )
}
