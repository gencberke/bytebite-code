// Design (pending proposal, GEN-289; not approved, nothing wired into the app): variations of the
// floating composer for the owner to compare. `line` is the composer drawn so far and stays the
// default; `card`, `footed`, `inline` and `capsule` change only where the controls sit and how
// the composer separates from the art (`FloatingComposer`'s `variant`). First all of them stacked
// on the scene at the conversation's width, then each in the full window.
import { contextUsage, draftImages, multilineDraft, queuedMessages } from '@/components/composer/composer-samples'
import { FloatingComposerDemo, type FloatingComposerDemoProps } from '@/components/composer/floating-composer-demo'
import type { FloatingComposerVariant } from '@/components/composer/floating-composer'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { AwaitingRequestRow } from '@/components/session-requests/awaiting-request-row'
import { editApproval } from '@/components/session-requests/request-samples'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { DockedTaskList } from '@/components/session-timeline/docked-task-list'
import { PlainFlow } from '@/components/session-timeline/plain-flow'
import { ReasoningRow } from '@/components/session-timeline/reasoning-row'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import {
  bars,
  interimReply,
  liveRun,
  longPrompt,
  reasoning,
  richAnswer,
  settledRun,
  taskList
} from '@/components/session-timeline/timeline-samples'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { UserMessage } from '@/components/session-timeline/user-message'
import { FloatingDock } from '@/components/session-view/floating-dock'
import { defineFixture } from '@/fixtures/define-fixture'
import { FloatingBackdrop } from './floating-backdrop'
import { FloatingScreenDemo, noop, ScreenTurnChangesLine, settledTurns } from './floating-screen-demo'

const variants: { variant: FloatingComposerVariant; label: string }[] = [
  { variant: 'line', label: 'A  line (today)' },
  { variant: 'card', label: 'B  card' },
  { variant: 'footed', label: 'C  footed' },
  { variant: 'inline', label: 'D  inline' },
  { variant: 'capsule', label: 'E  capsule' }
]

/** Every variation stacked on the scene, in the conversation's column, each with a plain label. */
function Lineup(composer: FloatingComposerDemoProps) {
  return (
    <div data-frame="floating" className="relative isolate overflow-hidden rounded-xl text-foreground">
      <FloatingBackdrop moving={false} moment={0} />
      <div className="relative mx-auto flex max-w-(--chat-content-max-width) flex-col gap-8 px-3 py-8">
        {variants.map(({ variant, label }) => (
          // Plain blocks, not sections with headings: the gallery reads those as its own states.
          <div key={variant} className="flex flex-col gap-3">
            <p className="px-1 text-xs whitespace-pre text-muted-foreground">{label}</p>
            <FloatingComposerDemo usage={contextUsage} codex {...composer} variant={variant} />
          </div>
        ))}
      </div>
    </div>
  )
}

const lineupWidth = 900

/** Idle, with an empty draft. */
export const lineup = defineFixture({ width: lineupWidth, render: () => <Lineup /> })

/** A three-line draft with one image. */
export const lineupWithDraft = defineFixture({
  width: lineupWidth,
  render: () => <Lineup draft={multilineDraft} attachments={draftImages.slice(0, 1)} />
})

/** A Turn works: Stop holds Send's slot, and one queued message docks above. */
export const lineupWorking = defineFixture({
  width: lineupWidth,
  render: () => <Lineup turn="working" canSteer queued={queuedMessages.slice(0, 1)} />
})

/** A Turn at work, as the conversation fixtures draw it. */
function WorkingTurns({ waiting }: { waiting?: boolean }) {
  return (
    <PlainFlow>
      <SessionTurn
        user={<UserMessage message={longPrompt} />}
        bar={bars.completed}
        work={<ToolRun run={settledRun} />}
        answer={<AssistantMessage message={richAnswer} showControls />}
        changes={<ScreenTurnChangesLine />}
      />
      <SessionTurn
        user={
          <UserMessage
            message={{
              text: 'Add a backpressure test with a slow reader, then run the engine tests.',
              timeLabel: '2:16 PM',
              delivery: 'sent'
            }}
          />
        }
        bar={bars.working}
        work={
          <>
            <ReasoningRow reasoning={reasoning} />
            <AssistantMessage message={interimReply} />
            <ToolRun run={liveRun} />
            {waiting ? <AwaitingRequestRow kind="approval" title="Allow edit? src/a.ts" /> : null}
          </>
        }
      />
    </PlainFlow>
  )
}

const atWork = { turn: 'working', canSteer: true } satisfies FloatingComposerDemoProps

/** The four states each variation shows in the full window. */
function windowStates(variant: FloatingComposerVariant) {
  return {
    /** Two settled Turns; the composer idle and empty. */
    settled: defineFixture({
      width: 1440,
      render: () => <FloatingScreenDemo timeline={settledTurns} composer={{ variant }} />
    }),
    /** A draft of several lines. */
    longDraft: defineFixture({
      width: 1440,
      render: () => <FloatingScreenDemo timeline={settledTurns} composer={{ variant, draft: multilineDraft }} />
    }),
    /** The Turn waits on an edit approval: the card and the task tray dock above. */
    withPendingApproval: defineFixture({
      width: 1440,
      render: () => (
        <FloatingScreenDemo
          timeline={<WorkingTurns waiting />}
          dock={
            <FloatingDock>
              <ApprovalCard request={editApproval} onChoose={noop} onCancel={noop} />
              <DockedTaskList list={taskList} />
            </FloatingDock>
          }
          composer={{ ...atWork, variant }}
        />
      )
    }),
    /** A narrower window without the detail column, while a Turn works. */
    narrow: defineFixture({
      width: 1100,
      render: () => <FloatingScreenDemo detail={false} timeline={<WorkingTurns />} composer={{ ...atWork, variant }} />
    })
  }
}

const card = windowStates('card')
export const cardSettled = card.settled
export const cardLongDraft = card.longDraft
export const cardWithPendingApproval = card.withPendingApproval
export const cardNarrow = card.narrow

const footed = windowStates('footed')
export const footedSettled = footed.settled
export const footedLongDraft = footed.longDraft
export const footedWithPendingApproval = footed.withPendingApproval
export const footedNarrow = footed.narrow

const inline = windowStates('inline')
export const inlineSettled = inline.settled
export const inlineLongDraft = inline.longDraft
export const inlineWithPendingApproval = inline.withPendingApproval
export const inlineNarrow = inline.narrow
/** Changes open beside a narrow window: the pill has no room for the labels, so the chips keep their icons. */
export const inlineNarrowWithChanges = defineFixture({
  width: 1100,
  render: () => (
    <FloatingScreenDemo
      detail={false}
      sidePanel="changes"
      timeline={<WorkingTurns />}
      composer={{ ...atWork, variant: 'inline' }}
    />
  )
})

const capsule = windowStates('capsule')
export const capsuleSettled = capsule.settled
export const capsuleLongDraft = capsule.longDraft
export const capsuleWithPendingApproval = capsule.withPendingApproval
export const capsuleNarrow = capsule.narrow
