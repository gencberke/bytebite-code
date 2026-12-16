// GEN-310. Pending drawings only. The same Session, task data and request controls in all three layouts.
import { useEffect, useState } from 'react'
import { SessionScreen } from '@/components/app-shell/session-screen-demo'
import { ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { QuestionCard } from '@/components/session-requests/question-card'
import { AwaitingRequestRow } from '@/components/session-requests/awaiting-request-row'
import { commandApproval } from '@/components/session-requests/request-samples'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { DockedTaskList } from '@/components/session-timeline/docked-task-list'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { TaskList, TaskRow, taskProgress } from '@/components/session-timeline/task-list'
import { bars, prompt } from '@/components/session-timeline/timeline-samples'
import type { TaskListView } from '@/components/session-timeline/timeline-view'
import { UserMessage } from '@/components/session-timeline/user-message'
import { ChevronDownMdIcon, TasksIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { ComposerDemo, type ComposerDemoProps } from './composer-demo'
import { mixedDraftAttachments } from './composer-samples'

export type Layout = 'current' | 'integrated' | 'layered'
export type Scene = 'question' | 'approval' | 'queue' | 'clear' | 'complete'

const plan: TaskListView = {
  tasks: [
    { id: 'read', text: 'Trace the payment handler', status: 'done' },
    { id: 'schema', text: 'Add the idempotency key migration', status: 'done' },
    { id: 'retry', text: 'Handle retries with the same key', status: 'in-progress' },
    { id: 'test', text: 'Test concurrent requests', status: 'pending' },
    { id: 'report', text: 'Summarize the changes', status: 'pending' }
  ]
}
const queued = [
  {
    id: 'retry',
    text: 'Check what happens if the first request times out.',
    settingsLabel: 'GPT-6 Luna · High · Workspace write'
  },
  { id: 'docs', text: 'Add a retry example to the API docs.', settingsLabel: 'GPT-6 Luna · High · Workspace write' }
]
const question = {
  id: 'retry',
  prompt: 'How long should we keep a payment key?',
  multiSelect: false,
  allowFreeText: true,
  optional: false,
  options: [
    { id: 'day', label: '24 hours (Recommended)' },
    { id: 'week', label: '7 days' }
  ]
}
// Both drawings keep the request and queue contiguous. A gives the draft its own
// inset edge inside one frame. B puts the pair on a narrower shelf behind the draft.
const dockContents = cn(
  'flex min-w-0 flex-col',
  '[&_[data-slot=request-card]]:rounded-none [&_[data-slot=request-card]]:border-0 [&_[data-slot=request-card]]:bg-transparent [&_[data-slot=request-card]]:shadow-none',
  '[&_[data-slot=queued-messages]]:m-0 [&_[data-slot=queued-messages]]:rounded-none [&_[data-slot=queued-messages]]:border-0 [&_[data-slot=queued-messages]]:bg-transparent [&_[data-slot=queued-messages]]:pb-2 [&_[data-slot=queued-messages]]:shadow-none [&_[data-slot=queued-messages]]:before:hidden',
  '[&_[data-slot=queued-messages][data-collapsed]]:pb-0 [&_[data-slot=queue-header]]:h-control-md [&_[data-slot=queue-header]]:pr-2 [&_[data-slot=queue-header]]:pl-4',
  '[&_[data-slot=request-card]+[data-slot=queued-messages]]:border-t [&_[data-slot=request-card]+[data-slot=queued-messages]]:border-border'
)
const docks = {
  integrated: {
    frame: cn(
      'rounded-composer surface-glass',
      '[&_[data-slot=card-composer]]:m-1.5 [&_[data-slot=composer-bar]]:rounded-lg [&_[data-slot=composer-bar]]:bg-chat-canvas [&_[data-slot=composer-bar]]:before:hidden',
      '[&_[data-slot=composer-bar]:not(:focus-within)]:shadow-none',
      '[&_[data-slot=composer-location]]:flex-1 [&_[data-slot=composer-location]]:justify-between'
    ),
    tray: cn(dockContents, '[&_[data-slot=queued-messages]]:pt-1')
  },
  layered: {
    frame: 'isolate',
    tray: cn(
      dockContents,
      'mx-composer-tray -mb-3 rounded-t-lg rounded-b-none surface-card pb-3',
      '[&_[data-slot=queued-messages]]:bg-inset [&_[data-slot=queued-messages]_li]:bg-card'
    )
  }
}
function tasksAt(done: number): TaskListView {
  return {
    tasks: plan.tasks.map((task, index) => ({
      ...task,
      status: index < done ? 'done' : index === done ? 'in-progress' : 'pending'
    }))
  }
}

function Progress({ updating }: { updating: boolean }) {
  const [open, setOpen] = useState(true)
  const [done, setDone] = useState(taskProgress(plan).done)
  // Demonstrate a pair of provider progress updates in Working, then hold the last live step.
  useEffect(() => {
    if (!updating || done >= plan.tasks.length - 1) return
    const timer = window.setTimeout(() => setDone(done + 1), 4000)
    return () => window.clearTimeout(timer)
  }, [done, updating])
  const list = tasksAt(done)
  return (
    <section className="flex flex-col gap-1 text-sm text-chat-foreground">
      <RowButton
        variant="quiet"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="h-control-sm px-1 text-chat-foreground-faint hover:text-chat-foreground-strong"
      >
        <TasksIcon className="size-4 shrink-0" />
        <span className="shrink-0 tabular-nums" aria-live="polite">
          {taskProgress(list).label}
        </span>
        <ChevronDownMdIcon className={cn('size-3.5 shrink-0', !open && '-rotate-90')} />
        {!open && <span className="truncate">{list.tasks[done]?.text}</span>}
      </RowButton>
      {open && (
        <ul className="flex flex-col gap-1.5 px-1 pb-1">
          {list.tasks.map((task) => (
            <TaskRow key={task.id} task={task} />
          ))}
        </ul>
      )}
    </section>
  )
}

export function Conversation({
  layout,
  scene,
  draftProps
}: {
  layout: Layout
  scene: Scene
  draftProps?: ComposerDemoProps
}) {
  const [receipt, setReceipt] = useState('')
  const complete = scene === 'complete'
  const current = layout === 'current'
  const asking = !receipt && (scene === 'question' || scene === 'approval')
  const request = !asking ? null : scene === 'question' ? (
    <QuestionCard
      questions={[question]}
      onCancel={() => setReceipt('Question dismissed')}
      onSubmit={([answer]) =>
        setReceipt(answer?.text || question.options.find((o) => o.id === answer?.optionIds[0])?.label || 'Answered')
      }
    />
  ) : (
    <ApprovalCard
      request={commandApproval}
      onChoose={(id) => setReceipt(commandApproval.options.find((o) => o.id === id)?.label ?? 'Answered')}
    />
  )
  const composer = (
    <ComposerDemo
      codex
      {...draftProps}
      turn={complete ? 'idle' : 'working'}
      canSteer
      queued={scene === 'queue' || scene === 'question' ? queued : []}
      initiallyCollapsedQueue={scene === 'question'}
      tray={current ? undefined : request}
      dockPreview={current ? undefined : docks[layout]}
    />
  )
  return (
    <SessionScreen
      sidebar={<ProjectViewSample />}
      composer={{}}
      timeline={
        <SessionTurn
          user={
            <UserMessage
              message={{ ...prompt, text: 'Add idempotency keys to payments so retries never charge twice.' }}
            />
          }
          bar={complete ? bars.completed : bars.working}
          work={
            <>
              <AssistantMessage
                message={{
                  text: 'The payment handler creates a new charge on every retry. I added a unique key to the migration and will reuse the original response when the key matches.',
                  timeLabel: '1:28 AM'
                }}
              />
              {!current && complete && <TaskList list={tasksAt(plan.tasks.length)} />}
            </>
          }
          answer={
            complete && (
              <AssistantMessage
                message={{
                  text: 'Retries now return the original payment. The concurrent request test passed.',
                  timeLabel: '1:31 AM'
                }}
                showControls
              />
            )
          }
          footer={
            <>
              {asking ? (
                <AwaitingRequestRow
                  kind={scene === 'question' ? 'question' : 'approval'}
                  title={scene === 'question' ? question.prompt : commandApproval.title}
                />
              ) : (
                receipt && (
                  <p role="status" className="text-sm text-muted-foreground">
                    {receipt}
                  </p>
                )
              )}
              {!current && !complete && <Progress updating={scene === 'clear'} />}
            </>
          }
        />
      }
      dock={
        current && (
          <>
            {request}
            {!complete && <DockedTaskList list={plan} />}
          </>
        )
      }
      composerPreview={composer}
    />
  )
}

// GEN-310: keep the accepted tray and the same live draft while comparing the card itself.
export const composerStates = ['Empty', 'Multiline', 'Attachments', 'Running', 'Question', 'Approval', 'Queue'] as const
export type ComposerState = (typeof composerStates)[number]
export type ComposerDesign = 'Current' | 'A' | 'B'
const cardStyles = {
  Current: '',
  A: cn(
    '[&_[data-slot=composer-bar]]:bg-popover [&_[data-slot=composer-bar]]:before:hidden [&_[data-slot=composer-bar]]:p-2',
    '[&_[data-slot=composer-bar]:not(:focus-within)]:shadow-none [&_[data-slot=composer-draft]]:px-1!',
    '[&_[data-slot=composer-foot]]:gap-1 [&_[data-slot=composer-location]]:flex-1 [&_[data-slot=composer-location]]:justify-between',
    // Match the visible Plus-to-permission gap. In compact mode keep the model name
    // after the permission label folds, then drop effort before shortening the name.
    '[&_[data-slot=composer-controls]]:@container/controls [&_[data-slot=composer-controls]]:mr-2',
    '[&_[data-compact]_.composer-track]:flex-nowrap [&_[data-compact]_.composer-track>button:last-child]:min-w-0 [&_[data-compact]_.composer-track>button:last-child]:shrink',
    '[&_[data-compact]_.composer-track>button:last-child>span[id]]:not-sr-only [&_[data-compact]_.composer-track>button:last-child>span[id]]:overflow-hidden',
    '[&_[data-slot=composer-location]_span[id]>span:first-child]:max-w-full [&_[data-slot=composer-location]_span[id]>span:first-child]:shrink-0 [&_[data-slot=composer-location]_span[id]>span+span]:shrink [&_[data-slot=composer-location]_span[id]>span+span]:overflow-hidden [&_[data-slot=composer-location]_span[id]>span+span]:text-ellipsis',
    '@max-[14rem]/controls:[&_[data-slot=composer-location]_span[id]>span+span]:sr-only',
    '@max-[10rem]/controls:[&_[data-slot=composer-location]_[data-slot=provider-mark]]:sr-only',
    '[&_[data-slot=composer-location]>button:not([data-warning])]:text-foreground [&_[data-slot=composer-attach]]:text-foreground',
    '[&_[aria-label=Attachments]_div[title]]:size-20 [&_[aria-label=Attachments]_div[title]:not(:has(img))]:w-24 [&_[aria-label=Attachments]_div[title]>span.truncate]:max-w-20'
  ),
  B: cn(
    '[&_[data-slot=composer-bar]]:rounded-xl [&_[data-slot=composer-bar]]:p-1',
    '[&_[data-slot=composer-draft]_textarea]:min-h-control-lg! [&_[data-slot=composer-draft]]:pb-1!',
    '[&_[data-slot=composer-foot]]:gap-1 [&_[data-slot=composer-foot]]:rounded-lg [&_[data-slot=composer-foot]]:bg-inset',
    '[&_[data-slot=composer-foot]>button]:rounded-lg [&_[data-slot=composer-foot]>button]:size-control-md',
    '[&_[aria-label=Attachments]_div[title]]:size-12 [&_[aria-label=Attachments]_div[title]:not(:has(img))]:w-28 [&_[aria-label=Attachments]_div[title]:not(:has(img))]:flex-row [&_[aria-label=Attachments]_div[title]>span.truncate]:max-w-20'
  )
}
const stateScenes: Record<ComposerState, Scene> = {
  Empty: 'complete',
  Multiline: 'complete',
  Attachments: 'complete',
  Running: 'clear',
  Question: 'question',
  Approval: 'approval',
  Queue: 'queue'
}
const examples: Partial<Record<ComposerState, ComposerDemoProps>> = {
  Multiline: {
    draft:
      'Check the retry path when the first payment times out.\nKeep the original response for repeated requests.\nAdd a test for two requests arriving at the same time.'
  },
  Attachments: {
    attachments: mixedDraftAttachments.filter((item) => item.status === 'ready'),
    skills: [{ id: 'code-review', label: 'code-review' }],
    draft: 'Review the retry changes against the attached notes.'
  }
}
export function ComposerComparison({ design, sample }: { design: ComposerDesign; sample: ComposerState }) {
  const scene = stateScenes[sample]
  return (
    <div className={cn('h-full [&>div]:h-full', cardStyles[design])}>
      <Conversation
        key={sample}
        layout="layered"
        scene={scene}
        draftProps={{
          ...examples[sample],
          showModeLabel: design === 'A',
          placeholder:
            scene !== 'complete' || design === 'Current'
              ? undefined
              : design === 'A'
                ? 'Message ByteBite Code'
                : 'Ask anything or type / for commands'
        }}
      />
    </div>
  )
}
