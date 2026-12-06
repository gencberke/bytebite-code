import { BranchIcon, CheckLgIcon, FolderGit2Icon } from '@/components/ui/icons'
import { useMemo, useRef, useState, type RefObject } from 'react'
import { Button } from '@/components/ui/button'
import { Command, CommandInput, CommandItem, CommandList, CommandStatus } from '@/components/ui/command'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { HeadlineLink } from '@/components/new-session/headline-link'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'
import type { BranchConfirmationView, BranchListView, BranchRowView } from './branch-picker-view'
import type { ComposerCheckoutView } from './composer-view'

type BranchPickerProps = {
  checkout: ComposerCheckoutView
  /** The list read for the open picker; absent while closed. */
  list?: BranchListView
  open: boolean
  onOpenChange: (open: boolean) => void
  /** `create` makes the branch from HEAD, then switches to it. */
  onPick: (branch: string, create: boolean) => void
  /** Why the checkout cannot change now; the label stays and says so. */
  disabledReason?: string
  /** A switch from this picker is in flight. */
  switching?: boolean
  /** Why the last switch was refused. */
  error?: string
  confirmation?: BranchConfirmationView
  onConfirm: (accepted: boolean) => void
  /** Fixtures only: a typed search, and an open picker that stays open when focus moves. */
  defaultQuery?: string
  pinned?: boolean
  /**
   * `headline`: the branch as a word of New session's headline (GEN-290), its list opening below
   * it. `label` by default: the checkout label, in an open Session's details (and under the
   * earlier composer's fixtures).
   */
  appearance?: 'label' | 'headline'
}

function checkoutTitle(checkout: ComposerCheckoutView) {
  return checkout.isWorktree
    ? `Worktree · ${checkout.label}`
    : checkout.detached
      ? `Detached HEAD · ${checkout.label}`
      : `Branch · ${checkout.label}`
}

/**
 * The checkout label, which opens the workspace repository's local branches:
 * pick one to switch to it, or type a new name to create it from HEAD (branch-switching spec).
 */
export function BranchPicker({
  checkout,
  list,
  open,
  onOpenChange,
  onPick,
  disabledReason,
  switching,
  error,
  confirmation,
  onConfirm,
  defaultQuery,
  pinned,
  appearance = 'label'
}: BranchPickerProps) {
  const trigger = useRef<HTMLButtonElement>(null)
  const Icon = checkout.isWorktree ? FolderGit2Icon : BranchIcon
  const disabled = disabledReason !== undefined
  const headline = appearance === 'headline'
  const label = (
    <PopoverTrigger asChild>
      {headline ? (
        <HeadlineLink
          ref={trigger}
          data-slot="headline-branch"
          title={disabled ? undefined : checkoutTitle(checkout)}
          aria-disabled={disabled || undefined}
          className={cn('max-w-48', disabled && 'cursor-default no-underline')}
        >
          {checkout.label}
        </HeadlineLink>
      ) : (
        <Button
          ref={trigger}
          variant="ghost"
          size="xs"
          data-slot="composer-checkout"
          title={disabled ? undefined : checkoutTitle(checkout)}
          aria-disabled={disabled || undefined}
          className={cn('min-w-0 max-w-44', disabled && 'opacity-50 hover:bg-transparent active:scale-100')}
        >
          <Icon />
          <span className="truncate">{checkout.label}</span>
        </Button>
      )}
    </PopoverTrigger>
  )
  return (
    <>
      <Popover open={open && !disabled} onOpenChange={(next) => (!next || !disabled) && onOpenChange(next)}>
        {disabled ? (
          <Tooltip>
            <TooltipTrigger asChild>{label}</TooltipTrigger>
            <TooltipContent>{disabledReason}</TooltipContent>
          </Tooltip>
        ) : (
          label
        )}
        <PopoverContent
          side={headline ? 'bottom' : 'top'}
          align={headline ? 'center' : 'start'}
          className="w-72 p-0"
          onFocusOutside={pinned ? (event) => event.preventDefault() : undefined}
        >
          <BranchList
            list={list ?? { status: 'loading' }}
            switching={switching}
            error={error}
            onPick={onPick}
            defaultQuery={defaultQuery}
          />
        </PopoverContent>
      </Popover>
      <BranchSwitchConfirmation confirmation={confirmation} onConfirm={onConfirm} returnFocus={trigger} />
    </>
  )
}

/**
 * Asks before switching the branch under other Sessions working in the same folder. Focus
 * returns to `returnFocus`, since the picker that asked is gone.
 */
export function BranchSwitchConfirmation({
  confirmation,
  onConfirm,
  returnFocus
}: {
  confirmation?: BranchConfirmationView
  onConfirm: (accepted: boolean) => void
  returnFocus: RefObject<HTMLElement | null>
}) {
  return (
    <Dialog open={confirmation !== undefined} onOpenChange={(next) => !next && onConfirm(false)}>
      {confirmation ? (
        <DialogContent
          showCloseButton={false}
          className="sm:max-w-md"
          onCloseAutoFocus={(event) => {
            // The picker that asked is gone; focus returns to its label.
            event.preventDefault()
            returnFocus.current?.focus()
          }}
        >
          <DialogHeader>
            <DialogTitle>Switch to {confirmation.branch}?</DialogTitle>
            <DialogDescription>
              {confirmation.workingSessions.length === 1 ? 'This session is' : 'These sessions are'} working in the same
              folder. Switching changes the branch under {confirmation.workingSessions.length === 1 ? 'it' : 'them'}.
            </DialogDescription>
          </DialogHeader>
          <ul className="surface-inset flex flex-col gap-1 px-3 py-2 text-row">
            {confirmation.workingSessions.map((title, index) => (
              <li key={index} className="truncate">
                {title}
              </li>
            ))}
          </ul>
          <DialogFooter>
            <Button variant="ghost" onClick={() => onConfirm(false)}>
              Cancel
            </Button>
            <Button onClick={() => onConfirm(true)}>Switch</Button>
          </DialogFooter>
        </DialogContent>
      ) : null}
    </Dialog>
  )
}

/**
 * The most rows the list mounts at once. A repository can hold thousands of branches; the search
 * still covers every one, and the rest are a search away.
 */
const SHOWN_BRANCHES = 100

/**
 * The rows a search shows: the branch named exactly as typed first, so the cap never hides it
 * behind longer names, then the other matches in the list's order, at most `SHOWN_BRANCHES` of
 * them, and how many more match. Only the shown rows are kept.
 */
function visibleBranches(branches: readonly BranchRowView[], name: string) {
  const needle = name.toLowerCase()
  const exact = name ? branches.find((branch) => branch.name === name) : undefined
  const shown: BranchRowView[] = exact ? [exact] : []
  let matched = shown.length
  for (const branch of branches) {
    if (branch === exact || (needle && !branch.name.toLowerCase().includes(needle))) continue
    matched++
    if (shown.length < SHOWN_BRANCHES) shown.push(branch)
  }
  return { shown, more: matched - shown.length, exact }
}

/** The search, the rows and the list's own states. Mounted per opening, so each opening starts unfiltered. */
export function BranchList({
  list,
  switching,
  error,
  onPick,
  defaultQuery
}: {
  list: BranchListView
  switching?: boolean
  error?: string
  onPick: (branch: string, create: boolean) => void
  defaultQuery?: string
}) {
  const [query, setQuery] = useState(defaultQuery ?? '')
  const name = query.trim()
  const branches = list.status === 'ready' ? list.branches : []
  const { shown, more, exact } = useMemo(() => visibleBranches(branches, name), [branches, name])
  const canCreate = list.status === 'ready' && name !== '' && !exact
  return (
    <Command shouldFilter={false} loop>
      <CommandInput
        autoFocus
        placeholder="Search branches"
        aria-label="Search branches"
        value={query}
        onValueChange={setQuery}
        disabled={list.status === 'unavailable'}
      />
      {error ? (
        <p role="alert" className="px-3 pt-2 text-xs break-words whitespace-pre-line text-destructive">
          {error}
        </p>
      ) : null}
      <CommandList aria-busy={switching || undefined}>
        {list.status === 'loading' ? (
          <CommandStatus>Loading branches…</CommandStatus>
        ) : list.status === 'unavailable' ? (
          <CommandStatus>{list.reason}</CommandStatus>
        ) : !shown.length && !canCreate ? (
          <CommandStatus>No branches</CommandStatus>
        ) : null}
        {shown.map((branch) => (
          <CommandItem
            key={branch.name}
            value={`branch:${branch.name}`}
            disabled={switching || branch.worktree !== undefined}
            onSelect={() => onPick(branch.name, false)}
          >
            <BranchIcon className="text-muted-foreground" />
            <span className="min-w-0 flex-1 truncate font-mono text-xs">{branch.name}</span>
            {branch.worktree !== undefined ? (
              <span
                className="flex min-w-0 max-w-28 items-center gap-1 text-xs text-muted-foreground"
                title={`Checked out in ${branch.worktree}`}
              >
                <FolderGit2Icon className="size-3.5" />
                <span className="truncate">{branch.worktree}</span>
              </span>
            ) : null}
            <CheckLgIcon className={cn('text-current', !branch.current && 'invisible')} />
          </CommandItem>
        ))}
        {more > 0 ? (
          <CommandStatus className="py-2">
            {more.toLocaleString()} more {more === 1 ? 'branch' : 'branches'}; search to find them
          </CommandStatus>
        ) : null}
        {canCreate ? (
          <CommandItem value="create-branch" disabled={switching} onSelect={() => onPick(name, true)}>
            <BranchIcon className="text-muted-foreground" />
            <span className="min-w-0 flex-1 truncate">
              Create branch <span className="font-mono text-xs">{name}</span>
            </span>
          </CommandItem>
        ) : null}
      </CommandList>
    </Command>
  )
}
