import { CheckLgIcon, FolderIcon, FolderOpenIcon, PlusIcon } from '@/components/ui/icons'
import { useState } from 'react'
import { ProjectIcon } from '@/components/session-list/project-icon'
import type { ProjectView } from '@/components/session-list/session-list-view'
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
import { HeadlineLink } from './headline-link'
import type { LaunchLocationView } from './new-session-view'

type ProjectPickerProps = {
  projects: ProjectView[]
  location: LaunchLocationView
  onProjectChange: (projectId: string) => void
  /** Use the projectless target. */
  onChooseFolder: () => void
  onAddProject: () => void
  recentFolders?: string[]
  onRecentFolder?: (path: string) => void
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
  managed?: boolean
}

/** The place as the headline names it: the Project, the folder's own name, or what is still to choose. */
function headlinePlace(location: LaunchLocationView) {
  if (location.kind === 'project') return { label: location.project.name, title: location.project.root }
  if (location.managed) return { label: 'without a project' }
  if (!location.path) return { label: 'Choose a folder' }
  return { label: location.path.split(/[\\/]/).filter(Boolean).at(-1) ?? location.path, title: location.path }
}

/**
 * Where the new session works: one of the projects, or a plain folder. It is the place as a word
 * of New session's headline (GEN-290), its list opening below it.
 */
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
  const headline = headlinePlace(location)
  const seen = new Set<string>()
  const duplicates = new Set<string>()
  for (const { name } of projects) {
    if (seen.has(name)) duplicates.add(name)
    seen.add(name)
  }
  const choose = (action: () => void) => {
    action()
    setOpen(false)
  }

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <HeadlineLink
          data-slot="headline-project"
          title={headline.title ?? headline.label}
          aria-description={headline.title}
        >
          {headline.label}
        </HeadlineLink>
      </PopoverTrigger>
      <PopoverContent
        align="center"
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
                  value={`${project.name} ${project.id} ${project.root ?? ''}`}
                  title={project.root}
                  onSelect={() => choose(() => onProjectChange(project.id))}
                >
                  <ProjectIcon className="text-muted-foreground" />
                  <span className="flex min-w-0 flex-1 flex-col">
                    <span className="truncate">{project.name}</span>
                    {duplicates.has(project.name) && project.root ? (
                      <span className="text-xs break-all text-muted-foreground">{project.root}</span>
                    ) : null}
                  </span>
                  <CheckLgIcon className={cn('ml-auto text-current', project.id !== selectedId && 'invisible')} />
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
                    <FolderIcon />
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
                <FolderOpenIcon />
                <span className="flex min-w-0 flex-col">
                  <span>{managed ? 'Without a project' : 'Without a project…'}</span>
                  <span className="text-xs text-muted-foreground">
                    {managed
                      ? 'Start in a separate workspace for this session.'
                      : 'Work in a folder. It can become a project later.'}
                  </span>
                </span>
              </CommandItem>
              <CommandItem value="add project" onSelect={() => choose(onAddProject)}>
                <PlusIcon />
                Add project…
              </CommandItem>
            </CommandGroup>
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  )
}
