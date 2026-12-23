import { useEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { FolderGit2Icon, WarningIcon } from '@/components/ui/icons'
import { PendingIcon } from '@/components/ui/pending-icon'
import { cn } from '@/lib/class-names'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'

/** The linked worktree a Session works in, as the delete dialog shows it. */
export type DeleteWorktreeView = {
  name: string
  /** The branch checked out there, which removal keeps. */
  branch?: string
  /** Titles of other Sessions that use the worktree; while there are any, removal is not offered. */
  sharedWith: string[]
  changed: number
  untracked: number
  locked: boolean
  /** The folder is already gone. */
  missing: boolean
  /** Why the changes could not be counted. */
  unreadable?: string
}

/**
 * How the dialog offers removal: a checkbox (recommended, wired), or for comparison a
 * Keep/Remove choice, or two confirm buttons.
 */
export type WorktreeRemovalLayout = 'checkbox' | 'choice' | 'buttons'

type DeleteSessionDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  title: string
  onConfirm: (removeWorktree: boolean) => void
  /** The Session's worktree; `loading` while the app reads it. Absent for a plain checkout. */
  worktree?: DeleteWorktreeView | 'loading'
  layout?: WorktreeRemovalLayout
  /** Fixture only: open with removal already chosen. */
  defaultRemove?: boolean
}

/** A permanent deletion of ByteBite Code history; for a worktree, optionally its folder too. */
export function DeleteSessionDialog({
  open,
  onOpenChange,
  title,
  onConfirm,
  worktree,
  layout = 'checkbox',
  defaultRemove = false
}: DeleteSessionDialogProps) {
  const [remove, setRemove] = useState(defaultRemove)
  useEffect(() => {
    if (!open) setRemove(defaultRemove)
  }, [open, defaultRemove])

  const view = worktree === 'loading' ? undefined : worktree
  const removable = view !== undefined && view.sharedWith.length === 0
  const removing = removable && remove
  const confirm = (removeWorktree: boolean) => {
    onConfirm(removeWorktree)
    onOpenChange(false)
  }

  const opener = useRef<HTMLElement | null>(null)
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        onCloseAutoFocus={(event) => {
          event.preventDefault()
          const target = opener.current?.isConnected
            ? opener.current
            : (document.querySelector<HTMLElement>(
                'textarea[aria-label="Message"]:not([data-pane-active="false"] *)'
              ) ?? document.querySelector<HTMLElement>('button[aria-label="Archived"]'))
          target?.focus({ preventScroll: true })
        }}
        onOpenAutoFocus={() => {
          const active = document.activeElement
          opener.current = active instanceof HTMLElement && active !== document.body ? active : null
        }}
        showCloseButton={false}
        className="sm:max-w-md"
      >
        <DialogHeader>
          <DialogTitle>Delete “{title}”?</DialogTitle>
          <DialogDescription>
            This session, its subagent sessions and their history will be permanently deleted from ByteBite Code.{' '}
            {worktree === undefined
              ? 'Workspace files and the provider conversation will remain.'
              : 'The provider conversation will remain.'}
          </DialogDescription>
        </DialogHeader>
        {worktree === 'loading' ? (
          // As tall as the unticked checkbox and worktree name it gives way to, so nothing jumps.
          <p data-slot="worktree-removal" className="flex min-h-10 items-start gap-2 text-sm text-muted-foreground">
            <PendingIcon className="mt-0.5" />
            Reading the worktree…
          </p>
        ) : view ? (
          <WorktreeRemoval view={view} layout={layout} remove={removing} onRemoveChange={setRemove} />
        ) : null}
        {/* Three buttons are wider than the dialog: they wrap rather than overflow it. */}
        <DialogFooter className={layout === 'buttons' && removable ? 'sm:flex-wrap' : undefined}>
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          {layout === 'buttons' && removable ? (
            <>
              <Button variant="outline" onClick={() => confirm(false)}>
                Delete, keep worktree
              </Button>
              <Button variant="destructive" onClick={() => confirm(true)}>
                Delete and remove worktree
              </Button>
            </>
          ) : (
            <Button variant="destructive" onClick={() => confirm(removing)}>
              {removing ? 'Delete and remove worktree' : 'Delete'}
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function WorktreeRemoval({
  view,
  layout,
  remove,
  onRemoveChange
}: {
  view: DeleteWorktreeView
  layout: WorktreeRemovalLayout
  remove: boolean
  onRemoveChange: (remove: boolean) => void
}) {
  const kept = view.branch ? (
    <>
      The branch <span className="font-mono text-xs">{view.branch}</span> stays.
    </>
  ) : (
    'Its branch stays.'
  )
  const facts = removalFacts(view)

  if (view.sharedWith.length > 0) {
    return (
      <div data-slot="worktree-removal" className="flex flex-col gap-1 text-sm">
        <WorktreeName name={view.name} />
        <p className="text-muted-foreground">
          {view.sharedWith.map((title) => `“${title}”`).join(', ')}{' '}
          {view.sharedWith.length === 1 ? 'also uses this worktree' : 'also use this worktree'}, so it stays.
        </p>
      </div>
    )
  }

  return (
    <div data-slot="worktree-removal" className="flex flex-col gap-2 text-sm">
      {layout === 'checkbox' ? (
        <label className="flex items-start gap-2">
          {/* On the label's first line, not centred on the block. */}
          <Checkbox
            className="mt-0.5"
            checked={remove}
            onCheckedChange={(checked) => onRemoveChange(checked === true)}
          />
          <span className="flex min-w-0 flex-col gap-0.5">
            <span className="font-medium">Also remove the worktree</span>
            <WorktreeName name={view.name} quiet />
          </span>
        </label>
      ) : (
        <WorktreeName name={view.name} />
      )}
      {layout === 'choice' ? (
        <ToggleGroup
          type="single"
          aria-label="Worktree"
          value={remove ? 'remove' : 'keep'}
          onValueChange={(choice) => {
            if (choice === 'keep' || choice === 'remove') onRemoveChange(choice === 'remove')
          }}
        >
          <ToggleGroupItem value="keep">Keep worktree</ToggleGroupItem>
          <ToggleGroupItem value="remove">Remove worktree</ToggleGroupItem>
        </ToggleGroup>
      ) : null}
      {/* With the checkbox the branch is news only once removal is chosen. */}
      {layout !== 'checkbox' || remove ? <p className={indent(layout, 'text-muted-foreground')}>{kept}</p> : null}
      {facts
        // What removal would lose matters only once removal is chosen.
        .filter((fact) => !fact.warning || remove || layout === 'buttons')
        .map((fact) => (
          <p
            key={fact.text}
            className={indent(
              layout,
              fact.warning ? 'flex items-start gap-1.5 text-status-warning-text' : 'text-muted-foreground'
            )}
          >
            {fact.warning ? <WarningIcon className="mt-0.5 size-3.5 shrink-0" aria-hidden /> : null}
            {fact.text}
          </p>
        ))}
    </div>
  )
}

/** Under a checkbox, lines start where its label does: the box's width plus the gap. */
function indent(layout: WorktreeRemovalLayout, className: string): string {
  return cn(layout === 'checkbox' && 'pl-6', className)
}

/** The worktree's folder name, literal and so in mono; `quiet` under a checkbox label that outranks it. */
function WorktreeName({ name, quiet = false }: { name: string; quiet?: boolean }) {
  return (
    <span className={cn('flex min-w-0 items-center gap-1.5', quiet && 'text-muted-foreground')}>
      <FolderGit2Icon className="size-3.5 shrink-0 text-muted-foreground" aria-hidden />
      <span className="break-all font-mono text-xs">{name}</span>
    </span>
  )
}

/** What removing this worktree would cost or why it may not happen, in plain lines. */
function removalFacts(view: DeleteWorktreeView): Array<{ text: string; warning: boolean }> {
  const facts: Array<{ text: string; warning: boolean }> = []
  if (view.missing)
    facts.push({ text: 'Its folder is already gone; removal only clears Git’s record.', warning: false })
  else if (view.unreadable) facts.push({ text: `Could not count its changes: ${view.unreadable}`, warning: true })
  else if (view.changed + view.untracked > 0)
    facts.push({ text: `${lossCount(view.changed, view.untracked)} will be lost.`, warning: true })
  if (view.locked) facts.push({ text: 'Git has locked this worktree; removal may be refused.', warning: false })
  return facts
}

function lossCount(changed: number, untracked: number): string {
  const parts = []
  if (changed > 0) parts.push(`${changed} changed ${changed === 1 ? 'file' : 'files'}`)
  if (untracked > 0) parts.push(`${untracked} untracked ${untracked === 1 ? 'file' : 'files'}`)
  return parts.join(' and ')
}
