import { Plus } from 'lucide-react'
import type { ReactNode } from 'react'
import { Button } from '@/components/ui/button'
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
    <section
      aria-label={label}
      data-slot="session-section"
      className="flex flex-col gap-0.5 not-first:mt-4"
    >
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
  children
}: {
  project: ProjectView
  count: number
  /** Shown on hover or focus: start a session in this project. */
  onNewSession?: () => void
  children: ReactNode
}) {
  return (
    <section aria-label={project.name} data-slot="project-group" className="flex flex-col gap-0.5 not-first:mt-3">
      <div className="group/project flex h-8 items-center gap-2 pr-1 pl-2 text-sidebar-foreground">
        <ProjectTile project={project} />
        <span className="min-w-0 flex-1 truncate text-row">{project.name}</span>
        {onNewSession ? (
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label={`New session in ${project.name}`}
            onClick={onNewSession}
            className="text-sidebar-secondary-foreground opacity-0 group-focus-within/project:opacity-100 can-hover:group-hover/project:opacity-100"
          >
            <Plus />
          </Button>
        ) : null}
        <span className="w-4 text-right text-xs text-sidebar-secondary-foreground tabular-nums">{count}</span>
      </div>
      {children}
    </section>
  )
}
