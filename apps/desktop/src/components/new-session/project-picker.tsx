import { Check, ChevronDown, Folder, FolderOpen, Plus } from 'lucide-react'
import { useState } from 'react'
import { ProjectTile } from '@/components/session-list/project-tile'
import type { ProjectView } from '@/components/session-list/session-list-view'
import { Button } from '@/components/ui/button'
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandSeparator
} from '@/components/ui/command'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/class-names'
import type { LaunchLocationView } from './new-session-view'

type ProjectPickerProps = {
  projects: ProjectView[]
  location: LaunchLocationView
  onProjectChange: (projectId: string) => void
  /** Pick a folder to work in without registering a project (O24). */
  onChooseFolder: () => void
  onAddProject: () => void
  recentFolders?: string[]
  onRecentFolder?: (path: string) => void
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
  managed?: boolean
}

/** Where the new session works: one of the projects, or a plain folder. */
export function ProjectPicker({
  projects,
  location,
  onProjectChange,
  onChooseFolder,
  onAddProject,
  recentFolders = [],
  onRecentFolder,
  defaultOpen,
  managed = false
}: ProjectPickerProps) {
  const [open, setOpen] = useState(defaultOpen ?? false)
  const selectedId = location.kind === 'project' ? location.project.id : undefined
  const choose = (action: () => void) => {
    action()
    setOpen(false)
  }

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button variant="outline" size="sm" className="max-w-56" aria-label="Project">
          {location.kind === 'project' ? <ProjectTile project={location.project} /> : <Folder />}
          <span className="truncate">
            {location.kind === 'project'
              ? location.project.name
              : location.managed
                ? 'Without a project'
                : location.path || 'Choose a folder'}
          </span>
          <ChevronDown className="text-muted-foreground" />
        </Button>
      </PopoverTrigger>
      <PopoverContent
        align="start"
        className="w-72 p-0"
        onFocusOutside={defaultOpen ? (event) => event.preventDefault() : undefined}
      >
        <Command loop>
          <CommandInput placeholder="Search projects" />
          <CommandList>
            <CommandEmpty>No project matches.</CommandEmpty>
            <CommandGroup heading="Projects">
              {projects.map((project) => (
                <CommandItem
                  key={project.id}
                  value={`${project.name} ${project.id}`}
                  onSelect={() => choose(() => onProjectChange(project.id))}
                >
                  <ProjectTile project={project} />
                  <span className="min-w-0 flex-1 truncate">{project.name}</span>
                  <Check className={cn('ml-auto text-current', project.id !== selectedId && 'invisible')} />
                </CommandItem>
              ))}
            </CommandGroup>
            {recentFolders.length ? (
              <CommandGroup heading="Recent folders">
                {recentFolders.map((path) => (
                  <CommandItem
                    key={path}
                    value={`folder ${path}`}
                    onSelect={() => choose(() => onRecentFolder?.(path))}
                  >
                    <Folder />
                    <span className="truncate">{path}</span>
                  </CommandItem>
                ))}
              </CommandGroup>
            ) : null}
            <CommandSeparator className="my-1" />
            <CommandGroup>
              <CommandItem
                value="without a project folder"
                onSelect={() => choose(onChooseFolder)}
                className="items-start py-1.5"
              >
                <FolderOpen />
                <span className="flex min-w-0 flex-col">
                  <span>{managed ? 'Without a project' : 'Without a project…'}</span>
                  <span className="text-xs text-muted-foreground">
                    {managed
                      ? 'Start in a managed workspace. Move to a project later.'
                      : 'Work in a folder. It can become a project later.'}
                  </span>
                </span>
              </CommandItem>
              <CommandItem value="add project" onSelect={() => choose(onAddProject)}>
                <Plus />
                Add project…
              </CommandItem>
            </CommandGroup>
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  )
}
