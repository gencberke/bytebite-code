import { useId, useState } from 'react'
import {
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger
} from '@/components/ui/dropdown-menu'
import { ArchiveIcon, StopIcon, XIcon } from '@/components/ui/icons'
import { ProviderMark } from './provider-mark'
import type { DelegatedArchiveTaskView } from './delegated-archive-view'
import {
  archivesWhenTheyEnd,
  archiveWhenTheyEnd,
  cancelArchive,
  delegatedResultsNotSent,
  delegatedTasksRunningLabel,
  newWorkCancels,
  stopAndArchive,
  stopAndArchiveNow,
  waitsForTasks
} from './delegated-archive-wording'

/** Titles the submenu names before it counts the rest; the Session shows every one. */
const namedTasks = 3

type DelegatedArchiveSubmenuProps = {
  tasks: readonly DelegatedArchiveTaskView[]
  /** An archive already waits for the tasks to end. */
  waiting?: boolean
  onArchiveWhenTheyEnd: () => void
  onStopAndArchive: () => void
  onCancelArchive: () => void
  /** Fixtures only: the submenu shows open and stays open. */
  pinOpen?: boolean
}

/**
 * Pending (GEN-69, variant B): the Session menu's Archive, while delegated tasks run, opens a
 * submenu that names them and offers the two archives; dismissing the menu is Cancel, as for
 * every menu. While an archive waits, the same place says so and offers to cancel it or to stop
 * the tasks now. The non-destructive choice comes first, so it takes focus on ArrowRight.
 */
export function DelegatedArchiveSubmenu({
  tasks,
  waiting = false,
  onArchiveWhenTheyEnd,
  onStopAndArchive,
  onCancelArchive,
  pinOpen = false
}: DelegatedArchiveSubmenuProps) {
  const describedBy = useId()
  const [open, setOpen] = useState(pinOpen)
  const stayOpen = pinOpen ? (event: Event) => event.preventDefault() : undefined
  const count = tasks.length
  const named = tasks.slice(0, namedTasks)
  const rest = count - named.length
  return (
    <DropdownMenuSub open={open} onOpenChange={(next) => setOpen(pinOpen || next)}>
      {waiting ? (
        <DropdownMenuSubTrigger className="items-start py-1.5 [&>svg:last-child]:mt-0.5">
          <ArchiveIcon className="mt-0.5" />
          <span className="flex min-w-0 flex-1 flex-col gap-0.5">
            <span>Archive</span>
            <span className="text-xs text-muted-foreground">{waitsForTasks(count)}</span>
          </span>
        </DropdownMenuSubTrigger>
      ) : (
        <DropdownMenuSubTrigger>
          <ArchiveIcon />
          Archive
        </DropdownMenuSubTrigger>
      )}
      <DropdownMenuSubContent className="w-72" aria-describedby={describedBy} onFocusOutside={stayOpen}>
        <div id={describedBy}>
          {waiting ? (
            <>
              <p className="menu-label">{archivesWhenTheyEnd(count)}</p>
              <p className="px-2 pb-1.5 text-xs text-muted-foreground">{newWorkCancels}</p>
            </>
          ) : (
            <>
              <p className="menu-label">{delegatedTasksRunningLabel(count)}</p>
              <ul className="flex flex-col">
                {named.map((task) => (
                  <li key={task.id} className="flex min-w-0 items-center gap-2 px-2 py-1 text-xs text-muted-foreground">
                    <ProviderMark provider={task.provider} iconClassName="size-3" />
                    <span className="min-w-0 flex-1 text-fade">{task.title}</span>
                  </li>
                ))}
              </ul>
              {rest > 0 ? <p className="px-2 py-1 text-xs text-muted-foreground">and {rest} more</p> : null}
              <p className="px-2 pt-1 pb-1.5 text-xs text-muted-foreground">{delegatedResultsNotSent(count)}</p>
            </>
          )}
        </div>
        <DropdownMenuSeparator />
        {waiting ? (
          <DropdownMenuItem onSelect={onCancelArchive}>
            <XIcon />
            {cancelArchive}
          </DropdownMenuItem>
        ) : (
          <DropdownMenuItem onSelect={onArchiveWhenTheyEnd}>
            <ArchiveIcon />
            {archiveWhenTheyEnd(count)}
          </DropdownMenuItem>
        )}
        <DropdownMenuItem variant="destructive" onSelect={onStopAndArchive}>
          <StopIcon />
          {waiting ? stopAndArchiveNow : stopAndArchive}
        </DropdownMenuItem>
      </DropdownMenuSubContent>
    </DropdownMenuSub>
  )
}
