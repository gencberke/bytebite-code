import { useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { PlusIcon } from '@/components/ui/icons'
import { ActivitySettingsMenu, type ActivitySettings } from './activity-settings-menu'
import { cn } from '@/lib/class-names'

export type SidebarView = 'projects' | 'activity'

type SidebarViewToggleProps = {
  view: SidebarView
  onViewChange?: (view: SidebarView) => void
  /** Absent on a phone, whose Activity has one fixed arrangement. */
  settings?: ActivitySettings
  /** Shown beside the tabs in Projects, where Activity has its settings. */
  onAddProject?: () => void
  children?: ReactNode
}

export function SidebarViewToggle({ view, onViewChange, settings, onAddProject, children }: SidebarViewToggleProps) {
  const [open, setOpen] = useState(false)
  if (!onViewChange) return children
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
                if (key === 'activity' && view === key && settings) {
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
        {view === 'activity' && settings && <ActivitySettingsMenu {...settings} open={open} onOpenChange={setOpen} />}
      </div>
      {children}
    </div>
  )
}
