import { Check, ChevronDown, FolderGit2, GitBranch, GitBranchPlus } from 'lucide-react'
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Command, CommandEmpty, CommandInput, CommandItem, CommandList } from '@/components/ui/command'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { cn } from '@/lib/class-names'
import type { GitCheckoutView, WorkspaceChoice } from './new-session-view'

type WorkspacePickerProps = {
  git: GitCheckoutView
  choice: WorkspaceChoice
  onChoiceChange: (choice: WorkspaceChoice) => void
  /** Fixtures only: open the menu, or the menu and its base-branch submenu. */
  defaultOpen?: 'workspace' | 'base-branch'
}

/**
 * In a Git folder: work in the checkout, in a new worktree from a chosen branch (answer 19),
 * or in an existing worktree (G2).
 */
export function WorkspacePicker({ git, choice, onChoiceChange, defaultOpen }: WorkspacePickerProps) {
  const worktree = choice.kind === 'worktree' ? git.worktrees.find((candidate) => candidate.id === choice.id) : undefined
  const Icon = choice.kind === 'new-worktree' ? GitBranchPlus : worktree ? FolderGit2 : GitBranch
  const stayOpen = defaultOpen ? (event: Event) => event.preventDefault() : undefined
  // The fixture pins the submenu open; Radix would close it when focus enters the parent menu.
  const pinSubmenu = defaultOpen === 'base-branch'
  const [subOpen, setSubOpen] = useState(pinSubmenu)
  const [open, setOpen] = useState(defaultOpen !== undefined)

  return (
    <DropdownMenu open={open} onOpenChange={setOpen} modal={false}>
      <DropdownMenuTrigger asChild>
        <Button variant="outline" size="sm" className="max-w-72" aria-label="Workspace">
          <Icon />
          {choice.kind === 'new-worktree' ? (
            <span className="truncate">
              New worktree <span className="text-muted-foreground">from {choice.baseBranch}</span>
            </span>
          ) : (
            <span className="truncate">{worktree ? worktree.name : git.branch}</span>
          )}
          <ChevronDown className="text-muted-foreground" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="w-80" onFocusOutside={stayOpen}>
        <WorkspaceItem selected={choice.kind === 'checkout'} icon={GitBranch} title="Current checkout" detail={`Work on ${git.branch} in the project folder.`} onSelect={() => onChoiceChange({ kind: 'checkout' })} />
        <DropdownMenuSub open={subOpen} onOpenChange={(open) => setSubOpen(pinSubmenu || open)}>
          <DropdownMenuSubTrigger
            className="relative items-start py-1.5 pl-8 [&>svg:last-child]:mt-0.5"
            // A click picks the new worktree from the current branch; the submenu refines it.
            onClick={() => {
              if (choice.kind !== 'new-worktree') onChoiceChange({ kind: 'new-worktree', baseBranch: git.branch })
            }}
          >
            <SelectedMark selected={choice.kind === 'new-worktree'} />
            <GitBranchPlus className="mt-0.5" />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span>New worktree</span>
              <span className="text-xs text-muted-foreground">
                A separate folder on a new branch from {choice.kind === 'new-worktree' ? choice.baseBranch : git.branch}.
              </span>
            </span>
          </DropdownMenuSubTrigger>
          <DropdownMenuSubContent className="w-64 p-0" onFocusOutside={stayOpen}>
            <BaseBranchList
              git={git}
              selected={choice.kind === 'new-worktree' ? choice.baseBranch : undefined}
              onSelect={(baseBranch) => {
                onChoiceChange({ kind: 'new-worktree', baseBranch })
                if (!pinSubmenu) setOpen(false)
              }}
            />
          </DropdownMenuSubContent>
        </DropdownMenuSub>
        {git.worktrees.length > 0 ? (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuLabel className="text-2xs font-semibold tracking-wider text-muted-foreground uppercase">Existing worktrees</DropdownMenuLabel>
            {git.worktrees.map((candidate) => (
              <WorkspaceItem
                key={candidate.id}
                selected={worktree?.id === candidate.id}
                icon={FolderGit2}
                title={candidate.name}
                detail={candidate.branch}
                monoDetail
                onSelect={() => onChoiceChange({ kind: 'worktree', id: candidate.id })}
              />
            ))}
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

function WorkspaceItem({
  selected,
  icon: Icon,
  title,
  detail,
  monoDetail,
  onSelect
}: {
  selected: boolean
  icon: typeof GitBranch
  title: string
  detail: string
  monoDetail?: boolean
  onSelect: () => void
}) {
  return (
    <DropdownMenuItem role="menuitemradio" aria-checked={selected} onSelect={onSelect} className="relative items-start pl-8">
      <SelectedMark selected={selected} />
      <Icon className="mt-0.5" />
      <span className="flex min-w-0 flex-col gap-0.5">
        <span className="truncate">{title}</span>
        <span className={cn('truncate text-xs text-muted-foreground', monoDetail && 'font-mono')}>{detail}</span>
      </span>
    </DropdownMenuItem>
  )
}

/** The radio dot of the shadcn radio item, so the checkout, new worktree and worktrees read as one choice. */
function SelectedMark({ selected }: { selected: boolean }) {
  return (
    <span aria-hidden="true" className="pointer-events-none absolute left-2 flex size-3.5 items-center justify-center pt-1">
      {selected ? <span className="size-2 rounded-full bg-current" /> : null}
    </span>
  )
}

/** Branches to start the new worktree from, with search. The checked-out branch comes first. */
function BaseBranchList({ git, selected, onSelect }: { git: GitCheckoutView; selected?: string; onSelect: (branch: string) => void }) {
  const branches = [git.branch, ...git.branches.filter((branch) => branch !== git.branch)]
  return (
    <Command
      className="bg-transparent"
      // Keep typing in the search box instead of the menu's own type-ahead; Esc still closes.
      onKeyDown={(event) => {
        if (event.key !== 'Escape' && event.key !== 'ArrowLeft') event.stopPropagation()
      }}
    >
      <CommandInput autoFocus placeholder="Search branches" className="h-9 text-xs" />
      <CommandList className="max-h-64 p-1">
        <CommandEmpty className="py-4 text-center text-xs text-muted-foreground">No branch matches.</CommandEmpty>
        {branches.map((branch) => (
          <CommandItem key={branch} value={branch} onSelect={() => onSelect(branch)} className="gap-2 text-xs">
            <GitBranch className="size-3.5" />
            <span className="min-w-0 flex-1 truncate font-mono">{branch}</span>
            {branch === git.branch ? <span className="text-2xs text-muted-foreground">current</span> : null}
            <Check className={cn('size-3.5', selected === branch ? 'opacity-100' : 'opacity-0')} />
          </CommandItem>
        ))}
      </CommandList>
    </Command>
  )
}
