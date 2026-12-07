// Pending (GEN-69): archiving a parent Session whose delegated tasks still run, in two variants
// for the owner to compare (D-77: "archive when it ends, stop it and archive, or cancel";
// docs/specs/session-delegation.md, "Stop, Quit, restart, archive and delete"). A asks in a dialog
// and shows a waiting archive as a line at the end of the conversation; B chooses in the Session
// menu's Archive submenu and shows a waiting archive in a tray on the composer. Nothing is built
// or wired: the engine's command exists, the choice, the waiting state and its Cancel do not.
import { useState, type ReactNode } from 'react'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import { UserMessage } from '@/components/session-timeline/user-message'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { IconButton } from '@/components/ui/icon-button'
import { BranchAltIcon, DotsHorizontalIcon, MailIcon, PencilIcon, PinIcon, TrashIcon } from '@/components/ui/icons'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { DelegatedArchiveDialog } from './delegated-archive-dialog'
import { DelegatedArchiveSubmenu } from './delegated-archive-menu'
import { blockedReason, delegatedArchive, parentTitle } from './delegated-archive-samples'
import type { ArchiveWaitView, DelegatedArchiveView } from './delegated-archive-view'
import { ArchiveWaitLine, ArchiveWaitTray } from './delegated-archive-wait'
import { newWorkStarted } from './delegated-archive-wording'
import { sessions } from './session-list-samples'
import { SessionRow } from './session-row'
import type { SessionRowView } from './session-list-view'

const noop = () => undefined
/** The pinned menu stays open while the gallery takes focus elsewhere. */
const stayOpen = (event: Event) => event.preventDefault()

const parentRow: SessionRowView = { ...sessions.engineIpc, title: parentTitle, state: 'background', timeLabel: '2m' }

const waiting: ArchiveWaitView = { state: 'waiting', taskCount: 2 }
const endedByWork: ArchiveWaitView = { state: 'ended', reason: newWorkStarted }
const endedByBlocker: ArchiveWaitView = { state: 'ended', reason: blockedReason }

/** The dialog over the window, local to the fixture so Escape, Cancel and the choices close it. */
function DialogA({ view }: { view: DelegatedArchiveView }) {
  const [open, setOpen] = useState(true)
  return (
    <div className="flex">
      {open ? null : (
        <Button variant="outline" size="sm" onClick={() => setOpen(true)}>
          Show the dialog again
        </Button>
      )}
      <DelegatedArchiveDialog
        open={open}
        onOpenChange={setOpen}
        view={view}
        onArchiveWhenTheyEnd={() => setOpen(false)}
        onStopAndArchive={() => setOpen(false)}
      />
    </div>
  )
}

/** The end of the parent's conversation: the Turn that delegated, settled, over the composer. */
function ConversationEnd({ after, tray, bare = false }: { after?: ReactNode; tray?: ReactNode; bare?: boolean }) {
  return (
    <ChatFrame>
      {bare ? null : (
        <SessionTurn
          user={
            <UserMessage
              message={{
                text: 'Have the pause and resume change reviewed, and the held-queue tests written, in parallel.',
                timeLabel: '2:04 PM',
                delivery: 'sent'
              }}
            />
          }
          bar={{ status: 'completed', durationLabel: '9s', model: 'Opus 5.5', tokensLabel: '6k tokens' }}
          work={null}
          answer={
            <AssistantMessage
              message={{
                text: 'I started two delegated tasks: a review of the change on Claude Code and the held-queue tests on Codex. Their results come back here when they end.',
                timeLabel: '2:04 PM'
              }}
            />
          }
        />
      )}
      {after}
      <ComposerDemo tray={tray} />
    </ChatFrame>
  )
}

/** Variant A's waiting line; Cancel takes it away, as the engine's dropped request would. */
function WaitingLineA() {
  const [view, setView] = useState<ArchiveWaitView | undefined>(waiting)
  return <ConversationEnd after={view ? <ArchiveWaitLine view={view} onCancel={() => setView(undefined)} /> : null} />
}

/** Variant B's waiting tray; Cancel takes it away. */
function WaitingTrayB({ initial, bare }: { initial: ArchiveWaitView; bare?: boolean }) {
  const [view, setView] = useState<ArchiveWaitView | undefined>(initial)
  const close = () => setView(undefined)
  return (
    <ConversationEnd
      bare={bare}
      tray={view ? <ArchiveWaitTray view={view} onCancel={close} onDismiss={close} /> : null}
    />
  )
}

/**
 * The sidebar row's "···" menu with Archive opened on its submenu. The other entries are the
 * Session menu's as built; the menu is drawn here, not by `SessionMenu`.
 */
function MenuB({ view, waiting = false }: { view: DelegatedArchiveView; waiting?: boolean }) {
  return (
    <SidebarFrame>
      <div className="h-96 w-180">
        <div className="w-67">
          <SessionRow
            session={parentRow}
            actions={
              <DropdownMenu modal={false} defaultOpen>
                <DropdownMenuTrigger asChild>
                  <IconButton
                    size="xs"
                    label={`Session actions: ${parentTitle}`}
                    tooltip="Session actions"
                    className="text-sidebar-secondary-foreground"
                  >
                    <DotsHorizontalIcon />
                  </IconButton>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" className="min-w-52" onFocusOutside={stayOpen}>
                  <DropdownMenuItem>
                    <PencilIcon />
                    Rename
                  </DropdownMenuItem>
                  <DropdownMenuItem>
                    <PinIcon />
                    Pin
                  </DropdownMenuItem>
                  <DropdownMenuItem>
                    <MailIcon />
                    Mark as unread
                  </DropdownMenuItem>
                  <DropdownMenuItem>
                    <BranchAltIcon />
                    Fork
                  </DropdownMenuItem>
                  <DropdownMenuSeparator />
                  <DelegatedArchiveSubmenu
                    tasks={view.tasks}
                    waiting={waiting}
                    onArchiveWhenTheyEnd={noop}
                    onStopAndArchive={noop}
                    onCancelArchive={noop}
                    pinOpen
                  />
                  <DropdownMenuItem variant="destructive">
                    <TrashIcon />
                    Delete…
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            }
          />
        </div>
      </div>
    </SidebarFrame>
  )
}

/** A: one running task. Cancel holds focus; Return and Escape both leave the Session as it was. */
export const dialogOneTaskA = defineFixture({ render: () => <DialogA view={delegatedArchive.oneTask} /> })

/** A: six running tasks with long titles; the well scrolls after four and takes focus to scroll. */
export const dialogSeveralTasksA = defineFixture({ render: () => <DialogA view={delegatedArchive.severalTasks} /> })

/** A: the choice was refused by another blocker; the reason stays in the dialog, which stays open. */
export const dialogRefusedA = defineFixture({ render: () => <DialogA view={delegatedArchive.refused} /> })

/** A: "Archive when they end" was chosen; the conversation ends with the waiting line and Cancel. */
export const waitingA = defineFixture({ render: () => <WaitingLineA /> })

/** A: the request ended without an archive, by new work (above) or by another blocker (below). */
export const notArchivedA = defineFixture({
  render: () => (
    <ChatFrame>
      <ArchiveWaitLine view={endedByWork} />
      <ArchiveWaitLine view={endedByBlocker} />
    </ChatFrame>
  )
})

/** B: one running task, named in the Archive submenu. */
export const menuOneTaskB = defineFixture({ render: () => <MenuB view={delegatedArchive.oneTask} /> })

/** B: six running tasks; the submenu names three and counts the rest. */
export const menuSeveralTasksB = defineFixture({ render: () => <MenuB view={delegatedArchive.severalTasks} /> })

/** B: while an archive waits, Archive says so and its submenu offers Cancel archive or Stop now. */
export const menuWaitingB = defineFixture({
  render: () => (
    <MenuB view={{ sessionTitle: parentTitle, tasks: delegatedArchive.severalTasks.tasks.slice(0, 2) }} waiting />
  )
})

/** B: "Archive when they end" was chosen; a tray on the composer says so, with Cancel. */
export const waitingB = defineFixture({ render: () => <WaitingTrayB initial={waiting} /> })

/** B: the choice was refused by another blocker; the menu closed, so the reason shows as archive's do. */
export const refusedB = defineFixture({
  render: () => (
    <ChatFrame>
      <ActionErrorNotice error={delegatedArchive.refused.refusal} />
    </ChatFrame>
  )
})

/** B: the request ended without an archive; the tray says why until it is dismissed. */
export const notArchivedB = defineFixture({
  render: () => (
    <div className="flex flex-col">
      <WaitingTrayB initial={endedByWork} bare />
      <WaitingTrayB initial={endedByBlocker} bare />
    </div>
  )
})
