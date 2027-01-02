// A Turn and the subagents it launched (owner, 2027-01-02). `journey` walks one conversation through
// every step; the other states hold one step or an edge case still.
import { useState, type ReactNode } from 'react'
import { ComposerDemo, type ComposerDemoProps } from '@/components/composer/composer-demo'
import { SubagentNotch } from '@/components/composer/subagent-notch'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { Button } from '@/components/ui/button'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { cn } from '@/lib/class-names'
import { AssistantMessage } from './assistant-message'
import { ChildWorkEndLine, ChildWorkGroup, ChildWorkRow, type ChildWorkGroupItem } from './child-work-row'
import { childApproval, childEvents, parentBars, parentDocsRun } from './child-work-samples'
import type { ChildWorkView } from './child-work-view'
import { childRequestTitle } from './child-work-wording'
import { SessionTurn } from './session-turn'
import type { TurnBarView } from './timeline-view'
import { ToolRun } from './tool-run'
import { UserMessage } from './user-message'

const noop = () => undefined
const marks = {
  codex: <ProviderMark provider={{ name: 'Codex', mark: 'codex' }} className="text-chat-foreground-faint" />,
  claude: <ProviderMark provider={{ name: 'Claude Code', mark: 'claude' }} className="text-chat-foreground-faint" />
}

function launch(
  id: string,
  title: string,
  state: ChildWorkView['state'],
  elapsedLabel: string,
  activity?: string,
  mark: keyof typeof marks = 'codex'
): ChildWorkGroupItem {
  return {
    child: {
      id,
      title,
      state,
      elapsedLabel,
      activity,
      ...(state === 'waiting' ? { waitingFor: 'approval' as const } : {})
    },
    providerMark: marks[mark],
    onSelect: noop
  }
}

const queue = {
  running: launch('queue', 'Queue crate', 'running', '1m 2s', 'Running cargo test -p bytebite-code-queue'),
  waiting: launch('queue', 'Queue crate', 'waiting', '1m 20s'),
  done: launch('queue', 'Queue crate', 'completed', '2m 40s')
}
const engine = {
  running: launch('engine', 'Engine crate', 'running', '1m 2s', 'Reading src/turn.rs', 'claude'),
  later: launch('engine', 'Engine crate', 'running', '3m 5s', 'Searching for resume_after_restart', 'claude'),
  done: launch('engine', 'Engine crate', 'completed', '4m 10s', undefined, 'claude')
}
/** The same subagent's second task: a launch of its own, so the first one's line stays as it was. */
const followUp = {
  running: launch('queue-2', 'Fix the restart case', 'running', '24s', 'Editing src/pause.rs'),
  done: launch('queue-2', 'Fix the restart case', 'completed', '1m 8s')
}

const ask = {
  text: 'Have one subagent review the queue crate and another the engine crate. Update the docs meanwhile.',
  timeLabel: '4:38 PM',
  delivery: 'sent' as const
}
const replies = {
  splitting: {
    text: 'I will have one agent review each crate and update the docs while they read.',
    timeLabel: '4:39 PM'
  },
  reviewed: {
    text: 'The queue review found one missed restart case; the engine review found nothing. I added a test for the case and it passes.',
    timeLabel: '4:44 PM'
  },
  launched: {
    text: 'Two agents are reviewing the crates. I updated the docs meanwhile and will report when they finish.',
    timeLabel: '4:42 PM'
  },
  findings: {
    text: 'The queue review found one missed restart case, so I gave the same agent the fix. The engine review found nothing.',
    timeLabel: '4:45 PM'
  }
}

/** The tasks started at one point of a Turn: one line, or two and more under a header. */
function Launches({ items, defaultExpanded }: { items: ChildWorkGroupItem[]; defaultExpanded?: boolean }) {
  if (items.length === 1) return <ChildWorkRow {...items[0]!} />
  return <ChildWorkGroup items={items} defaultExpanded={defaultExpanded} />
}

/** The app's Turn, with its work around the subagents it launched. */
function SubagentTurn({
  user,
  bar,
  message,
  launches,
  after,
  waiting = false,
  current,
  answer,
  defaultExpanded
}: {
  user: ReactNode
  bar: TurnBarView
  message?: ReactNode
  launches: ChildWorkGroupItem[]
  after?: ReactNode
  waiting?: boolean
  current?: { bar: TurnBarView; work: ReactNode }
  answer?: ReactNode
  defaultExpanded?: boolean
}) {
  const split = waiting || !!current
  return (
    <SessionTurn
      user={user}
      bar={bar}
      split={
        split
          ? { before: { ...bar, phase: waiting ? 'waitingForSubagents' : 'beforeWait' }, current: current?.bar }
          : undefined
      }
      launches={(shown) =>
        shown ? (
          <>
            {split ? message : null}
            <Launches items={launches} />
          </>
        ) : null
      }
      work={(open, line) => (
        <>
          {open ? (
            <>
              {message}
              <Launches items={launches} />
              {after}
            </>
          ) : null}
          {line}
          {current?.work}
        </>
      )}
      answer={answer}
      defaultExpanded={defaultExpanded}
    />
  )
}

/** A conversation above the real demo composer, with the notch on top of whatever its tray holds. */
function SessionFrame({
  children,
  live,
  disconnected,
  request,
  narrow = false,
  composer
}: {
  children: ReactNode
  live: ChildWorkGroupItem[]
  disconnected?: boolean
  request?: ReactNode
  narrow?: boolean
  composer?: ComposerDemoProps
}) {
  return (
    <div className={cn('flex flex-col gap-6 bg-chat-canvas px-4 py-6 text-chat-foreground', narrow ? 'w-90' : 'w-180')}>
      {children}
      <div className="flex flex-col gap-2">
        <SubagentNotch items={live} stale={disconnected} onOpen={noop} />
        {/* Above the notch's tucked foot, as the card covers its own tray's. */}
        <div className="relative">
          <ComposerDemo codex {...composer} tray={request} />
        </div>
      </div>
    </div>
  )
}

function LaunchTurn({
  launches,
  settled = true,
  expanded
}: {
  launches: ChildWorkGroupItem[]
  settled?: boolean
  expanded?: boolean
}) {
  return (
    <SubagentTurn
      user={<UserMessage message={ask} />}
      bar={settled ? parentBars.severalSettled : parentBars.severalWorking}
      launches={launches}
      after={<ToolRun run={parentDocsRun} />}
      answer={settled ? <AssistantMessage message={replies.launched} /> : undefined}
      defaultExpanded={expanded}
    />
  )
}

/** The Turn the two results woke, in which the parent gives the queue agent its second task. */
function FollowUpTurn({ next }: { next: ChildWorkGroupItem }) {
  return (
    <SubagentTurn
      user={
        <div className="flex flex-col">
          <ChildWorkEndLine child={queue.done.child} providerMark={queue.done.providerMark} onSelect={noop} />
          <ChildWorkEndLine child={engine.done.child} providerMark={engine.done.providerMark} onSelect={noop} />
        </div>
      }
      bar={{ ...parentBars.originSettled, model: parentBars.severalSettled.model }}
      launches={[next]}
      answer={<AssistantMessage message={replies.findings} />}
    />
  )
}

/**
 * One Turn whose agent waits for its subagents: work, wait, then the rest. `part` is how far it got.
 */
function WaitingTurn({
  launches,
  part
}: {
  launches: ChildWorkGroupItem[]
  part: 'working' | 'waiting' | 'continuing' | 'done'
}) {
  const laterWork = <ToolRun run={childEvents.testRun} />
  return (
    <SubagentTurn
      user={<UserMessage message={ask} />}
      bar={
        part === 'done'
          ? { ...parentBars.severalSettled, durationLabel: '4m 51s' }
          : { status: 'working', durationLabel: '2m 8s' }
      }
      message={<AssistantMessage message={replies.splitting} />}
      launches={launches}
      after={
        <>
          <ToolRun run={parentDocsRun} />
          {part === 'done' ? laterWork : null}
        </>
      }
      waiting={part === 'waiting'}
      current={
        part === 'continuing' ? { bar: { status: 'working', durationLabel: '12s' }, work: laterWork } : undefined
      }
      answer={part === 'done' ? <AssistantMessage message={replies.reviewed} /> : undefined}
    />
  )
}

const steps = [
  { label: 'Agent works', part: 'working', launches: [queue.running, engine.running] },
  { label: 'Agent waits', part: 'waiting', launches: [queue.running, engine.running] },
  { label: 'One finished', part: 'waiting', launches: [queue.done, engine.later] },
  { label: 'Agent goes on', part: 'continuing', launches: [queue.done, engine.done] },
  { label: 'Turn done', part: 'done', launches: [queue.done, engine.done] }
] as const

function Journey() {
  const [step, setStep] = useState(0)
  const { part, launches } = steps[step]!
  const open = part !== 'done'
  return (
    <div className="flex flex-col gap-3">
      <div role="group" aria-label="Step" className="flex flex-wrap gap-1">
        {steps.map(({ label }, index) => (
          <Button
            key={label}
            size="sm"
            variant={index === step ? 'secondary' : 'ghost'}
            aria-pressed={index === step}
            onClick={() => setStep(index)}
          >
            {label}
          </Button>
        ))}
      </div>
      {/* The Turn is open until its last part ends, so Stop stays through the wait. */}
      <SessionFrame key={String(open)} live={[...launches]} composer={{ turn: open ? 'working' : 'idle' }}>
        <WaitingTurn launches={[...launches]} part={part} />
      </SessionFrame>
    </div>
  )
}

/** One Turn, step by step: the lines keep their place from the first step to the last. */
export const journey = defineFixture({ render: () => <Journey /> })

/** Nothing left but to wait: the work is folded, no wait call shows, and the subagents stand last. */
export const agentWaits = defineFixture({
  render: () => (
    <SessionFrame live={[queue.done, engine.later]} composer={{ turn: 'working' }}>
      <WaitingTurn launches={[queue.done, engine.later]} part="waiting" />
    </SessionFrame>
  )
})

/** The results arrived: the same Turn goes on below, and the work before the wait stays folded. */
export const agentGoesOn = defineFixture({
  render: () => (
    <SessionFrame live={[queue.done, engine.done]} composer={{ turn: 'working' }}>
      <WaitingTurn launches={[queue.done, engine.done]} part="continuing" />
    </SessionFrame>
  )
})

/** The Turn ended: all its work is under one line, as in any Turn, and history shows the same. */
export const agentDone = defineFixture({
  render: () => (
    <SessionFrame live={[queue.done, engine.done]}>
      <WaitingTurn launches={[queue.done, engine.done]} part="done" />
    </SessionFrame>
  )
})

/** The parent still works: tool calls stand around the two fixed lines. */
export const turnWorking = defineFixture({
  render: () => (
    <SessionFrame live={[queue.running, engine.running]} composer={{ turn: 'working' }}>
      <LaunchTurn launches={[queue.running, engine.running]} settled={false} />
    </SessionFrame>
  )
})

/** The Turn ended and folded while one still runs: same lines, same order, above the reply. */
export const turnEnded = defineFixture({
  render: () => (
    <SessionFrame live={[queue.done, engine.later]}>
      <LaunchTurn launches={[queue.done, engine.later]} />
    </SessionFrame>
  )
})

/** A second task for the same subagent: its first line stays, and the new Turn has its own. */
export const followUpTask = defineFixture({
  render: () => (
    <SessionFrame live={[followUp.running, engine.done]}>
      <LaunchTurn launches={[queue.done, engine.done]} />
      <FollowUpTurn next={followUp.running} />
    </SessionFrame>
  )
})

/** A child's approval and a queued message fill the tray; the notch stands on it. */
export const approvalAndQueue = defineFixture({
  render: () => (
    <SessionFrame
      live={[queue.waiting, engine.running]}
      request={
        <ApprovalCard
          request={{ ...childApproval, title: childRequestTitle(queue.waiting.child.title, childApproval.title) }}
          onChoose={noop}
        />
      }
      composer={{
        turn: 'working',
        queued: [{ id: 'docs', text: 'Add the restart case to the queue docs.', settingsLabel: 'GPT-6 Luna · High' }]
      }}
    >
      <LaunchTurn launches={[queue.waiting, engine.running]} settled={false} />
    </SessionFrame>
  )
})

/** The list could not be read: the last known lines stay, and the notch drops to neutral badges. */
export const connectionLost = defineFixture({
  render: () => (
    <SessionFrame live={[queue.running, engine.running]} disconnected>
      <LaunchTurn launches={[queue.running, engine.running]} />
    </SessionFrame>
  )
})

/** Every state in words. Stopped and unknown no longer read as done. */
export const everyState = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col">
        {[
          queue.running,
          launch('starting', 'Queue crate, nothing reported yet', 'running', '2s'),
          launch('waiting', 'Runtime crate', 'waiting', '52s'),
          engine.done,
          launch('failed', 'Contracts crate', 'failed', '9s'),
          launch('stopped', 'Provider crate', 'stopped', '21s'),
          launch('unknown', 'Desktop shell', 'unknown', '40s'),
          launch('ended', 'Release notes', 'ended', '1m 5s', undefined, 'claude')
        ].map((item) => (
          <Launches key={item.child.id} items={[item]} />
        ))}
      </div>
    </ChatFrame>
  )
})

const fanOut = [
  queue.done,
  engine.later,
  launch('runtime', 'Runtime crate', 'running', '3m 2s', 'Running cargo clippy'),
  launch('contracts', 'Contracts crate', 'failed', '9s'),
  launch('desktop', 'Desktop shell', 'completed', '1m 50s', undefined, 'claude'),
  launch('provider', 'Provider crate', 'completed', '2m 12s')
]

/** The same two subagents with their group folded: the stacked marks and counts stay. */
export const groupFolded = defineFixture({
  render: () => (
    <ChatFrame>
      <Launches items={[queue.running, engine.running]} defaultExpanded={false} />
      <Launches items={[queue.done, engine.later]} defaultExpanded={false} />
      <Launches items={[queue.done, engine.done]} defaultExpanded={false} />
    </ChatFrame>
  )
})

/** Six at once: the group starts folded, and the notch counts past its fifth mark. */
export const wideFanOut = defineFixture({
  render: () => (
    <SessionFrame live={fanOut}>
      <Launches items={fanOut} />
      <Launches items={fanOut} defaultExpanded />
    </SessionFrame>
  )
})

const longTitle = launch(
  'long',
  'Check every restart path of the queue against the spec and list the ones without a test',
  'running',
  '2m 4s',
  'Reading crates/bytebite-code-queue/tests/restart_after_pause_with_held_head.rs'
)

/** A 360px column: the title gives way and the activity keeps a readable start. */
export const narrowColumn = defineFixture({
  render: () => (
    <SessionFrame live={[longTitle, engine.done]} narrow>
      <LaunchTurn launches={[longTitle, engine.done]} />
    </SessionFrame>
  )
})
