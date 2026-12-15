import { BranchIcon, CheckLgIcon, ChevronDownMdIcon, FolderGit2Icon } from '@/components/ui/icons'
import { useMemo, useState, type KeyboardEvent, type Ref } from 'react'
import { Button } from '@/components/ui/button'
import { Command, CommandInput, CommandItem, CommandList, CommandStatus } from '@/components/ui/command'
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
import { BranchList } from '@/components/composer/branch-picker'
import type { BranchListView } from '@/components/composer/branch-picker-view'
import { visibleBranches } from '@/components/composer/branch-search'
import { HeadlineLink } from './headline-link'
import type { GitCheckoutView, WorkspaceChoice } from './new-session-view'

/** The current checkout's own branches (D-65), offered in its submenu: switch to one or create one. */
export type CheckoutBranchesView = {
  list: BranchListView
  onPick: (branch: string, create: boolean) => void
  /** Why the last pick was refused. */
  error?: string
}

type WorkspacePickerProps = {
  git: GitCheckoutView
  choice: WorkspaceChoice
  onChoiceChange: (choice: WorkspaceChoice) => void
  /** Fixtures only: open the menu, or the menu and one of its submenus. */
  defaultOpen?: 'workspace' | 'base-branch' | 'checkout-branch'
  /**
   * `headline` (pending, GEN-74): the words of New session's headline after its lead word (see
   * `workspaceLead`), opening the menu below them. `control` by default: the composer capsule's button.
   */
  appearance?: 'control' | 'headline'
  /** With it, Current checkout opens a submenu of its branches, as the branch picker does. */
  checkoutBranches?: CheckoutBranchesView
  /** The headline's words for the current checkout; the checked-out branch by default. */
  checkoutLabel?: string
  /** Opening reads the worktrees and branches again. */
  onOpenChange?: (open: boolean) => void
  /** The headline trigger, where focus returns after a dialog the menu led to. */
  triggerRef?: Ref<HTMLButtonElement>
}

/**
 * The headline's word before the workspace: "on main", "using a new worktree from main", "using
 * ledger-api-review". Not "in": the headline already says "in <project>".
 */
export function workspaceLead(choice: WorkspaceChoice): HeadlineLead {
  return choice.kind === 'checkout' ? 'on' : 'using'
}

/** The word that leads into the workspace in New session's headline. */
export type HeadlineLead = 'on' | 'in' | 'using'

/**
 * In a Git folder: work in the checkout, in a new worktree from a chosen branch (answer 19),
 * or in an existing worktree (G2).
 */
export function WorkspacePicker({
  git,
  choice,
  onChoiceChange,
  defaultOpen,
  appearance = 'control',
  checkoutBranches,
  checkoutLabel,
  onOpenChange,
  triggerRef
}: WorkspacePickerProps) {
  const worktree =
    choice.kind === 'worktree' ? git.worktrees.find((candidate) => candidate.id === choice.id) : undefined
  const Icon = choice.kind === 'new-worktree' ? BranchIcon : worktree ? FolderGit2Icon : BranchIcon
  const stayOpen = defaultOpen ? (event: Event) => event.preventDefault() : undefined
  // The fixture pins the submenu open; Radix would close it when focus enters the parent menu.
  const pinSubmenu = defaultOpen === 'base-branch'
  const pinCheckoutSubmenu = defaultOpen === 'checkout-branch'
  const [subOpen, setSubOpen] = useState(pinSubmenu)
  const [checkoutSubOpen, setCheckoutSubOpen] = useState(pinCheckoutSubmenu)
  const [open, setOpenState] = useState(defaultOpen !== undefined)
  const setOpen = (next: boolean) => {
    setOpenState(next)
    onOpenChange?.(next)
  }
  const headline = appearance === 'headline'
  const headlineWords =
    choice.kind === 'new-worktree'
      ? `a new worktree from ${choice.baseBranch}`
      : worktree
        ? worktree.name
        : (checkoutLabel ?? git.branch)
  const checkoutItem = checkoutBranches ? (
    <DropdownMenuSub open={checkoutSubOpen} onOpenChange={(next) => setCheckoutSubOpen(pinCheckoutSubmenu || next)}>
      <DropdownMenuSubTrigger
        className="items-start py-1.5 [&>svg:last-child]:mt-0.5"
        // A click picks the checkout as it is; the submenu switches or creates its branch.
        onClick={() => {
          if (choice.kind !== 'checkout') onChoiceChange({ kind: 'checkout' })
        }}
      >
        <BranchIcon className="mt-0.5" />
        <span className="flex min-w-0 flex-1 flex-col gap-0.5">
          <span>Current checkout</span>
          <span className="truncate text-xs text-muted-foreground">Work on {git.branch} in the project folder.</span>
        </span>
        <SelectedMark selected={choice.kind === 'checkout'} />
      </DropdownMenuSubTrigger>
      <DropdownMenuSubContent className="w-72 p-0" onFocusOutside={stayOpen}>
        <div
          // Keep typing in the search box instead of the menu's own type-ahead; Esc still closes.
          onKeyDown={(event: KeyboardEvent<HTMLDivElement>) => {
            if (event.key !== 'Escape' && event.key !== 'ArrowLeft') event.stopPropagation()
          }}
        >
          <BranchList
            list={checkoutBranches.list}
            error={checkoutBranches.error}
            onPick={(branch, create) => {
              onChoiceChange({ kind: 'checkout' })
              checkoutBranches.onPick(branch, create)
              if (!pinCheckoutSubmenu) setOpen(false)
            }}
          />
        </div>
      </DropdownMenuSubContent>
    </DropdownMenuSub>
  ) : (
    <WorkspaceItem
      selected={choice.kind === 'checkout'}
      icon={BranchIcon}
      title="Current checkout"
      detail={`Work on ${git.branch} in the project folder.`}
      onSelect={() => onChoiceChange({ kind: 'checkout' })}
    />
  )

  return (
    <DropdownMenu open={open} onOpenChange={setOpen} modal={false}>
      <DropdownMenuTrigger asChild>
        {headline ? (
          <HeadlineLink
            ref={triggerRef}
            data-slot="headline-workspace"
            aria-label="Workspace"
            title={headlineWords}
            className="max-w-72"
          >
            {headlineWords}
          </HeadlineLink>
        ) : (
          <Button variant="outline" size="sm" className="max-w-72" aria-label="Workspace">
            <Icon />
            {choice.kind === 'new-worktree' ? (
              <span className="truncate">
                New worktree <span className="text-muted-foreground">from {choice.baseBranch}</span>
              </span>
            ) : (
              <span className="truncate">{worktree ? worktree.name : git.branch}</span>
            )}
            <ChevronDownMdIcon className="text-muted-foreground" />
          </Button>
        )}
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align={headline ? 'center' : 'start'}
        side={headline ? 'bottom' : undefined}
        className="w-80"
        onFocusOutside={stayOpen}
      >
        {checkoutItem}
        {git.newWorktreeUnavailable ? null : (
          <DropdownMenuSub open={subOpen} onOpenChange={(open) => setSubOpen(pinSubmenu || open)}>
            <DropdownMenuSubTrigger
              className="items-start py-1.5 [&>svg:last-child]:mt-0.5"
              // A click picks the new worktree from the current branch; the submenu refines it.
              onClick={() => {
                if (choice.kind !== 'new-worktree') onChoiceChange({ kind: 'new-worktree', baseBranch: git.branch })
              }}
            >
              <FolderGit2Icon className="mt-0.5" />
              <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                <span>New worktree</span>
                <span className="text-xs text-muted-foreground">
                  A separate folder on a new branch from{' '}
                  {choice.kind === 'new-worktree' ? choice.baseBranch : git.branch}.
                </span>
              </span>
              <SelectedMark selected={choice.kind === 'new-worktree'} />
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
        )}
        {git.worktrees.length > 0 ? (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuLabel>Existing worktrees</DropdownMenuLabel>
            {git.worktrees.map((candidate) => (
              <WorkspaceItem
                key={candidate.id}
                selected={worktree?.id === candidate.id}
                icon={FolderGit2Icon}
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
  icon: typeof BranchIcon
  title: string
  detail: string
  monoDetail?: boolean
  onSelect: () => void
}) {
  return (
    <DropdownMenuItem role="menuitemradio" aria-checked={selected} onSelect={onSelect} className="items-start py-1.5">
      <Icon className="mt-0.5" />
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="truncate">{title}</span>
        <span className={cn('truncate text-xs text-muted-foreground', monoDetail && 'font-mono')}>{detail}</span>
      </span>
      <SelectedMark selected={selected} />
      {/* Where the submenu rows have their chevron, so every check sits in one column. */}
      <span aria-hidden="true" className="size-4 shrink-0" />
    </DropdownMenuItem>
  )
}

/** The chosen row's trailing check, as in the branch lists beside it; the space stays when unchosen. */
function SelectedMark({ selected }: { selected: boolean }) {
  return <CheckLgIcon aria-hidden="true" className={cn('mt-0.5 text-current', !selected && 'invisible')} />
}

/**
 * Branches to start the new worktree from, with search. The checked-out branch comes first. Like
 * the branch picker's list, it mounts at most a window of rows and searches the rest itself.
 */
function BaseBranchList({
  git,
  selected,
  onSelect
}: {
  git: GitCheckoutView
  selected?: string
  onSelect: (branch: string) => void
}) {
  const [query, setQuery] = useState('')
  const name = query.trim()
  const rows = useMemo(
    () => [git.branch, ...git.branches.filter((branch) => branch !== git.branch)].map((branch) => ({ name: branch })),
    [git.branch, git.branches]
  )
  const { shown, more } = useMemo(() => visibleBranches(rows, name), [rows, name])
  return (
    <Command
      className="bg-transparent"
      shouldFilter={false}
      // Keep typing in the search box instead of the menu's own type-ahead; Esc still closes.
      onKeyDown={(event: KeyboardEvent<HTMLDivElement>) => {
        if (event.key !== 'Escape' && event.key !== 'ArrowLeft') event.stopPropagation()
      }}
    >
      <CommandInput
        autoFocus
        placeholder="Search branches"
        aria-label="Search branches"
        value={query}
        onValueChange={setQuery}
      />
      <CommandList className="max-h-64">
        {!shown.length ? <CommandStatus>No branch matches.</CommandStatus> : null}
        {shown.map(({ name: branch }) => (
          <CommandItem key={branch} value={branch} onSelect={() => onSelect(branch)}>
            <BranchIcon />
            <span className="min-w-0 flex-1 truncate font-mono text-xs">{branch}</span>
            {branch === git.branch ? <span className="text-xs text-muted-foreground">current</span> : null}
            <CheckLgIcon className={cn('text-current', selected !== branch && 'invisible')} />
          </CommandItem>
        ))}
        {more > 0 ? (
          <CommandStatus className="py-2">
            {more.toLocaleString('en-US')} more {more === 1 ? 'branch' : 'branches'}; search to find them
          </CommandStatus>
        ) : null}
      </CommandList>
    </Command>
  )
}
