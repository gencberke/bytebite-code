// Design (pending, GEN-270): the Projects section before the first Project.
import type { ReactNode } from 'react'
import { ByteBiteArt } from '@/components/brand/bytebite-art'
import { Button } from '@/components/ui/button'

type ProjectsEmptyProps = {
  onAddProject: () => void
  /** The drawing above the line; the picture of ByteBite unless a candidate passes another. */
  art?: ReactNode
}

/** What the Projects section shows while there is no Project: the drawing, one line and the action. */
export function ProjectsEmpty({ onAddProject, art }: ProjectsEmptyProps) {
  return (
    <div data-slot="projects-empty" className="flex flex-col items-center gap-3 px-3 pt-4 pb-6 text-center">
      {art ?? <ByteBiteArt name="noProjects" className="w-44 text-sidebar-foreground" />}
      <div className="flex flex-col gap-0.5">
        <p className="text-row text-sidebar-foreground">No projects yet</p>
        <p className="text-xs text-sidebar-secondary-foreground">Add a folder to start a session in it.</p>
      </div>
      <Button variant="outline" size="sm" onClick={onAddProject}>
        Add project
      </Button>
    </div>
  )
}
