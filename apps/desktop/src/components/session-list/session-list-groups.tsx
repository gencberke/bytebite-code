import { ChevronDown, ChevronRight, Ellipsis, Plus } from 'lucide-react'
import type { ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { SessionTitleEditor } from './session-title-editor'
import { ProjectTile } from './project-tile'
import type { ProjectView } from './session-list-view'

/**
 * A top-level section of the sidebar: Pinned and Projects in the project view; Needs you,
 * Working, Recent or the date groups in the activity view. Space above it and a category
 * label set it apart, so sections never read as more sessions. No rule between sections
 * (owner's choice).
 */
export function SessionSection({ label, count, children }: { label: string; count?: number; children: ReactNode }) {
  return (
    <section aria-label={label} data-slot="session-section" className="flex flex-col gap-0.5 not-first:mt-4">
      <header className="flex h-7 items-center gap-2 px-2 text-2xs font-semibold tracking-wider text-sidebar-secondary-foreground uppercase">
        <span className="min-w-0 flex-1 truncate">{label}</span>
        {count !== undefined && <span className="tabular-nums">{count}</span>}
      </header>
      {children}
    </section>
  )
}

/**
 * A project and its sessions in the project view, after Codex: the project name and the
 * session titles share one size and weight and start at the same edge, so the tile alone
 * marks the project, and space between groups marks where one ends. Rows inside a group
 * take `underProject` to align with the name.
 */
export function ProjectGroup({
  project,
  count,
  onNewSession,
  children,
  expanded = true,
  onToggle,
  renaming,
  onRenameCommit,
  onRenameCancel,
  actions
}: {
  project: ProjectView
  count: number
  onNewSession?: () => void
  children: ReactNode
  expanded?: boolean
  onToggle?: () => void
  renaming?: boolean
  onRenameCommit?: (name: string) => void
  onRenameCancel?: () => void
  actions?: {
    pinned: boolean
    onRename: () => void
    onPin: () => void
    onMoveUp: () => void
    onMoveDown: () => void
    onRemove: () => void
  }
}) {
  return (
    <section
      aria-label={project.name}
      data-slot="project-group"
      data-project-id={project.id}
      className="flex flex-col gap-0.5 not-first:mt-3"
    >
      <div className="group/project flex h-8 items-center gap-1 pr-1 pl-1 text-sidebar-foreground">
        {onToggle ? (
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label={`${expanded ? 'Collapse' : 'Expand'} ${project.name}`}
            aria-expanded={expanded}
            onClick={onToggle}
          >
            {expanded ? <ChevronDown /> : <ChevronRight />}
          </Button>
        ) : (
          <span className="size-6 shrink-0" />
        )}
        <ProjectTile project={project} />
        {renaming && onRenameCommit && onRenameCancel ? (
          <SessionTitleEditor
            title={project.name}
            label="Project title"
            onCommit={onRenameCommit}
            onCancel={onRenameCancel}
          />
        ) : (
          <span className="min-w-0 flex-1 truncate text-row">{project.name}</span>
        )}
        {onNewSession ? (
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label={`New session in ${project.name}`}
            onClick={onNewSession}
            className="text-sidebar-secondary-foreground can-hover:opacity-0 can-hover:group-hover/project:opacity-100 can-hover:group-focus-within/project:opacity-100 can-hover:group-has-[[data-state=open]]/project:opacity-100"
          >
            <Plus />
          </Button>
        ) : null}
        {actions ? (
          <DropdownMenu modal={false}>
            <DropdownMenuTrigger asChild>
              <Button
                variant="ghost"
                size="icon-xs"
                aria-label={`Project actions: ${project.name}`}
                className="can-hover:opacity-0 can-hover:group-hover/project:opacity-100 can-hover:group-focus-within/project:opacity-100 data-[state=open]:opacity-100"
              >
                <Ellipsis />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem onSelect={actions.onRename}>Rename</DropdownMenuItem>
              <DropdownMenuItem onSelect={actions.onPin}>{actions.pinned ? 'Unpin' : 'Pin'}</DropdownMenuItem>
              <DropdownMenuItem onSelect={actions.onMoveUp}>Move up</DropdownMenuItem>
              <DropdownMenuItem onSelect={actions.onMoveDown}>Move down</DropdownMenuItem>
              <DropdownMenuItem variant="destructive" onSelect={actions.onRemove}>
                Remove…
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        ) : null}
        <span className="w-4 text-right text-xs text-sidebar-secondary-foreground tabular-nums">{count}</span>
      </div>
      {expanded ? children : null}
    </section>
  )
}
