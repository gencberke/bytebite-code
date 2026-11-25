// Design (pending, 2026-11-25): the controls under the pill gathered into a shelf attached to it,
// beside today's free row for comparison. Two shapes: one shelf across the pill, or one under each end.
import { FolderClosed, FolderGit2, GitBranch } from 'lucide-react'
import type { ReactNode } from 'react'
import { DockedTaskList } from '@/components/session-timeline/docked-task-list'
import { taskList } from '@/components/session-timeline/timeline-samples'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { contextUsage, contextUsageCritical, multilineDraft } from './composer-samples'
import type { ComposerTurnState } from './composer-view'
import { ComposerShelf } from './composer-shelf'
import { InfoChip, PillComposer } from './pill-composer'
import { PillRunControls, PillSessionComposer } from './pill-composer-demo'

function State({ name, children }: { name: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-3">
      <h3 className="px-2 text-xs text-chat-foreground-faint">{name}</h3>
      {children}
    </section>
  )
}

function ShelfComposer({
  variant,
  turn,
  draft,
  critical,
  branch = 'main',
  worktree
}: {
  variant: 'whole' | 'split'
  turn?: ComposerTurnState
  draft?: string
  critical?: boolean
  branch?: string
  worktree?: boolean
}) {
  return (
    <div className="flex flex-col">
      <PillComposer turn={turn} draft={draft} />
      <ComposerShelf
        variant={variant}
        leading={
          <>
            <InfoChip icon={<FolderClosed />} label="sphyrna-v2" />
            <InfoChip icon={worktree ? <FolderGit2 /> : <GitBranch />} label={branch} />
          </>
        }
        trailing={<PillRunControls usage={critical ? contextUsageCritical : contextUsage} />}
      />
    </div>
  )
}

/** Today's free row, then the two shelf shapes, in the same states. */
export const comparison = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="h-72" />
      <State name="Today: free row under the pill">
        <PillSessionComposer usage={contextUsage} />
      </State>
      <State name="A · One shelf across the pill">
        <ShelfComposer variant="whole" />
      </State>
      <State name="B · A shelf under each end">
        <ShelfComposer variant="split" />
      </State>
    </ChatFrame>
  )
})

export const wholeShelf = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="h-72" />
      <State name="Draft, in a worktree">
        <ShelfComposer
          variant="whole"
          draft="Gather the controls into a shelf under the pill."
          branch="composer-shelf"
          worktree
        />
      </State>
      <State name="Wrapped draft">
        <ShelfComposer variant="whole" draft={multilineDraft} />
      </State>
      <State name="Working, task list above, context nearly full">
        <div className="flex flex-col gap-2">
          <DockedTaskList list={taskList} />
          <ShelfComposer variant="whole" turn="working" critical />
        </div>
      </State>
    </ChatFrame>
  )
})

export const splitShelves = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="h-72" />
      <State name="Draft, in a worktree">
        <ShelfComposer
          variant="split"
          draft="Gather the controls into a shelf under the pill."
          branch="composer-shelf"
          worktree
        />
      </State>
      <State name="Wrapped draft">
        <ShelfComposer variant="split" draft={multilineDraft} />
      </State>
      <State name="Working, task list above, context nearly full">
        <div className="flex flex-col gap-2">
          <DockedTaskList list={taskList} />
          <ShelfComposer variant="split" turn="working" critical />
        </div>
      </State>
    </ChatFrame>
  )
})
