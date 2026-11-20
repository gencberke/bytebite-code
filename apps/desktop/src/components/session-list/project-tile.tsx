import { cn } from '@/lib/class-names'
import type { ProjectColor, ProjectView } from './session-list-view'

// Literal class names so Tailwind generates each one.
const tileColor: Record<ProjectColor, string> = {
  teal: 'bg-project-teal/20 text-project-teal',
  violet: 'bg-project-violet/20 text-project-violet',
  amber: 'bg-project-amber/20 text-project-amber',
  rose: 'bg-project-rose/20 text-project-rose',
  sky: 'bg-project-sky/20 text-project-sky',
  lime: 'bg-project-lime/20 text-project-lime',
  orange: 'bg-project-orange/20 text-project-orange',
  fuchsia: 'bg-project-fuchsia/20 text-project-fuchsia'
}

/** A project's initials on its identity color. */
export function ProjectTile({ project, className }: { project: ProjectView; className?: string }) {
  return (
    <span
      data-slot="project-tile"
      aria-hidden="true"
      className={cn(
        // ui-check-ignore type-scale, font-weight: the initials are a mark drawn to the tile's size, like an icon
        'flex size-5 shrink-0 items-center justify-center rounded-xs text-3xs font-semibold uppercase',
        tileColor[project.color],
        className
      )}
    >
      {project.initials}
    </span>
  )
}
