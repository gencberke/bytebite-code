// Pending (GEN-69): archiving a parent Session whose delegated tasks still run (D-77: "archive
// when it ends, stop it and archive, or cancel"; docs/specs/session-delegation.md, "Stop, Quit,
// restart, archive and delete"). The owner chose variant A on 2026-12-07: a dialog naming the
// running tasks, and a waiting archive as a line at the end of the conversation. Variant B (the
// Session menu's submenu and a tray on the composer) was not chosen and is gone.
import { useState, type ReactNode } from 'react'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { UserMessage } from '@/components/session-timeline/user-message'
import { Button } from '@/components/ui/button'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { DelegatedArchiveDialog } from './delegated-archive-dialog'
import { blockedReason, delegatedArchive } from './delegated-archive-samples'
import type { ArchiveWaitView, DelegatedArchiveView } from './delegated-archive-view'
import { ArchiveWaitLine } from './delegated-archive-wait'
import { newWorkStarted } from './delegated-archive-wording'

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
function ConversationEnd({ after }: { after?: ReactNode }) {
  return (
    <ChatFrame>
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
      {after}
      <ComposerDemo />
    </ChatFrame>
  )
}

/** Variant A's waiting line; Cancel takes it away, as the engine's dropped request would. */
function WaitingLineA() {
  const [view, setView] = useState<ArchiveWaitView | undefined>(waiting)
  return <ConversationEnd after={view ? <ArchiveWaitLine view={view} onCancel={() => setView(undefined)} /> : null} />
}

/** A: one running task. Cancel holds focus; Return and Escape both leave the Session as it was. */
export const dialogOneTaskA = defineFixture({ render: () => <DialogA view={delegatedArchive.oneTask} /> })

/** A: six running tasks with long titles; the well scrolls after four and takes focus to scroll. */
export const dialogSeveralTasksA = defineFixture({ render: () => <DialogA view={delegatedArchive.severalTasks} /> })

/** A: the choice was refused by another blocker; the reason stays in the dialog, which stays open. */
export const dialogRefusedA = defineFixture({ render: () => <DialogA view={delegatedArchive.refused} /> })

/**
 * A: Archive again while an archive waits offers the same choice and says it waits; Archive when
 * they end keeps the request, Stop and archive replaces it.
 */
export const dialogWaitingA = defineFixture({ render: () => <DialogA view={delegatedArchive.waiting} /> })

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
