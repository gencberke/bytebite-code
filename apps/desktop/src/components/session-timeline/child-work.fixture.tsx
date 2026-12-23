// GEN-308 redesigned subagent presentation: compact tool-like rows in the parent Turn
// (4 visible states, single unified subagent icon + status indicator) that open full
// subagent details in the right side panel (PanelTabs). Never presented as a background task.
import { useState, type ReactNode } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { AwaitingRequestRow } from '@/components/session-requests/awaiting-request-row'
import { QuestionCard } from '@/components/session-requests/question-card'
import { PanelTabs } from '@/components/side-panel/panel-tabs'
import type { PanelTabView } from '@/components/side-panel/panel-tabs-view'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { PanelFrame } from '@/fixtures/panel-frame'
import { AssistantMessage } from './assistant-message'
import { ChildWorkPanel, SubagentsPanel, type SubagentListEntry } from './child-work-panel'
import { HistoryContent } from './history-content'
import { ChildWorkEndLine, ChildWorkGroup, ChildWorkMessage, ChildWorkRow } from './child-work-row'
import {
  afterTurn,
  childApproval,
  childEvents,
  childWork,
  deliveredTasks,
  deliveryConversation,
  exploreActivity,
  exploreText,
  parentAnswers,
  parentBars,
  parentDocsRun,
  parentPrompts,
  pingActivity,
  requestNoticeConversation,
  researcherActivity,
  reviewActivity,
  severalLive,
  severalSettled
} from './child-work-samples'
import { childRequestTitle, childWorkAskedLine } from './child-work-wording'
import { PlainNotice } from './notice-row'
import { SessionTurn } from './session-turn'
import { TaskList } from './task-list'
import { ToolRun } from './tool-run'
import { UserMessage } from './user-message'

const codexMark = <ProviderMark provider={{ name: 'Codex', mark: 'codex' }} className="text-chat-foreground-faint" />
const claudeMark = (
  <ProviderMark provider={{ name: 'Claude Code', mark: 'claude' }} className="text-chat-foreground-faint" />
)
const antigravityMark = (
  <ProviderMark provider={{ name: 'Antigravity', mark: 'antigravity' }} className="text-chat-foreground-faint" />
)
const delegatedMark = claudeMark

const noop = () => undefined

function Labeled({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-1">
      <h3 className="text-xs text-muted-foreground">{name}</h3>
      {children}
    </div>
  )
}

/** Realistic split frame: chat conversation on the left, right side panel with one `Subagents` tab on the right. */
function SplitSessionFrame({ chat, panel }: { chat: ReactNode; tabTitle?: string; panel: ReactNode }) {
  const tabs: PanelTabView[] = [
    { id: 'changes', kind: 'changes', title: 'Changes', files: 3 },
    { id: 'files', kind: 'files', title: 'Files' },
    { id: 'subagents', kind: 'subagent', title: 'Subagents' }
  ]
  return (
    <div className="flex h-128 w-full max-w-5xl gap-2 rounded-xl bg-sidebar p-2">
      <div className="flex min-w-0 flex-1 flex-col overflow-y-auto rounded-xl bg-panel px-6 py-4 text-chat-foreground">
        {chat}
      </div>
      <div className="flex w-96 shrink-0 flex-col overflow-hidden rounded-xl bg-panel text-foreground">
        <PanelTabs
          tabs={tabs}
          currentId="subagents"
          onSelect={noop}
          onCloseTab={noop}
          onNewTab={noop}
          onClosePanel={noop}
        >
          {panel}
        </PanelTabs>
      </div>
    </div>
  )
}

const pingRunningActivity = <ToolRun run={pingActivity.running} defaultExpanded />
const pingDoneActivity = <ToolRun run={pingActivity.done} />
const exploreRunningActivity = (
  <>
    <ToolRun run={exploreActivity.running} defaultExpanded />
    <ChildWorkMessage text={exploreText} />
  </>
)
const exploreDoneActivity = <ToolRun run={exploreActivity.done} />

/**
 * Every subagent state on the compact timeline row: 4 visible states (running, waiting, done,
 * failed), one unified subagent icon across all states, and status communicated only by the
 * ring/dot beside it and the state text. Stopped, unreported, and restart-lost group under
 * muted "done" on the row.
 */
export const allStates = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col gap-4">
        <Labeled name="Active (working, background, approval and answer)">
          <ChildWorkRow child={childWork.pingRunning} providerMark={codexMark} />
          <ChildWorkRow child={childWork.exploreBackground} providerMark={claudeMark} />
          <ChildWorkRow child={childWork.pingWaiting} providerMark={codexMark} />
          <ChildWorkRow child={childWork.exploreAsking} providerMark={claudeMark} />
        </Labeled>
        <Labeled name="Settled (done — completed, stopped, unreported, lost at restart; failed with red dot)">
          <ChildWorkRow child={childWork.pingCompleted} providerMark={codexMark} />
          <ChildWorkRow child={childWork.pingStopped} providerMark={codexMark} />
          <ChildWorkRow child={childWork.researcherEnded} providerMark={antigravityMark} />
          <ChildWorkRow child={childWork.pingUnknown} providerMark={codexMark} />
          <ChildWorkRow child={childWork.pingFailed} providerMark={codexMark} />
        </Labeled>
        <Labeled name="Selected (currently open in the right side panel)">
          <ChildWorkRow child={childWork.exploreRunning} providerMark={claudeMark} selected />
        </Labeled>
        <Labeled name="Detached subagent end lines (never shown as background tasks)">
          <ChildWorkEndLine child={childWork.exploreCompleted} providerMark={claudeMark} />
          <ChildWorkEndLine
            child={{ ...childWork.exploreCompleted, state: 'failed', elapsedLabel: '4m 2s' }}
            providerMark={claudeMark}
          />
        </Labeled>
      </div>
    </ChatFrame>
  )
})

/** Split view: compact row in the parent Turn, clicking opens live detail in the right side panel. */
export const splitPanelRunning = defineFixture({
  render: () => (
    <SplitSessionFrame
      tabTitle={childWork.exploreRunning.title}
      chat={
        <SessionTurn
          user={<UserMessage message={parentPrompts.claude} />}
          bar={parentBars.working}
          work={<ChildWorkRow child={childWork.exploreRunning} providerMark={claudeMark} selected onSelect={noop} />}
        />
      }
      panel={
        <ChildWorkPanel
          child={childWork.exploreRunning}
          providerMark={claudeMark}
          activity={exploreRunningActivity}
          onBack={noop}
        />
      }
    />
  )
})

export const splitPanelLoading = defineFixture({
  render: () => (
    <SplitSessionFrame
      chat={<ChildWorkRow child={childWork.pingCompleted} providerMark={claudeMark} selected onSelect={noop} />}
      panel={
        <SubagentsPanel
          entries={[]}
          selectedId={childWork.pingCompleted.id}
          onBack={noop}
          onSelect={noop}
          feedback={<HistoryContent view={{ pending: true }} onRetry={noop} />}
        />
      }
    />
  )
})

/** Split view: settled subagent open in the right side panel with brief, work, result and model. */
export const splitPanelSettled = defineFixture({
  render: () => (
    <SplitSessionFrame
      tabTitle={childWork.pingCompleted.title}
      chat={
        <SessionTurn
          user={<UserMessage message={parentPrompts.codex} />}
          bar={parentBars.codexSettled}
          work={<ChildWorkRow child={childWork.pingCompleted} providerMark={codexMark} selected onSelect={noop} />}
          answer={<AssistantMessage message={parentAnswers.codex} />}
          defaultExpanded
        />
      }
      panel={
        <ChildWorkPanel
          child={childWork.pingCompleted}
          providerMark={codexMark}
          activity={pingDoneActivity}
          onBack={noop}
        />
      }
    />
  )
})

/** Split view: detached subagent still running after the parent Turn settles — stays subagent work, never a background task. */
export const splitPanelAfterTurn = defineFixture({
  render: () => (
    <SplitSessionFrame
      tabTitle={childWork.exploreBackground.title}
      chat={
        <SessionTurn
          user={<UserMessage message={parentPrompts.claude} />}
          bar={parentBars.claudeSettled}
          work={<ToolRun run={parentDocsRun} />}
          kept={<ChildWorkRow child={childWork.exploreBackground} providerMark={claudeMark} selected onSelect={noop} />}
          answer={<AssistantMessage message={parentAnswers.claude} />}
        />
      }
      panel={
        <ChildWorkPanel
          child={childWork.exploreBackground}
          providerMark={claudeMark}
          activity={exploreRunningActivity}
          onBack={noop}
        />
      }
    />
  )
})

/** Split view: stopped / unreported / lost-at-restart subagents show muted "done" on the row and explain why in the right side panel. */
export const splitPanelUnreported = defineFixture({
  render: () => (
    <SplitSessionFrame
      tabTitle={childWork.researcherEnded.title}
      chat={
        <SessionTurn
          user={<UserMessage message={parentPrompts.antigravity} />}
          bar={parentBars.antigravitySettled}
          work={
            <ChildWorkRow child={childWork.researcherEnded} providerMark={antigravityMark} selected onSelect={noop} />
          }
          answer={<AssistantMessage message={parentAnswers.antigravity} />}
          defaultExpanded
        />
      }
      panel={
        <ChildWorkPanel
          child={childWork.researcherEnded}
          providerMark={antigravityMark}
          activity={<ToolRun run={researcherActivity.done} defaultExpanded />}
          onBack={noop}
        />
      }
    />
  )
})

/** Interactive split view with inline reports, View activity and Back. */
function InteractiveGroupSplit({ initialSelectedId }: { initialSelectedId?: string }) {
  const [selectedId, setSelectedId] = useState<string | undefined>(initialSelectedId)
  const entries: SubagentListEntry[] = severalLive.map((child) => ({
    child,
    providerMark: codexMark,
    providerName: 'Codex',
    activity: child.state === 'running' ? pingRunningActivity : exploreDoneActivity
  }))
  return (
    <SplitSessionFrame
      chat={
        <div className="flex flex-col gap-6">
          <SessionTurn
            user={<UserMessage message={parentPrompts.several} />}
            bar={parentBars.severalWorking}
            work={
              <ChildWorkGroup
                items={severalLive.map((child) => ({
                  child,
                  providerMark: codexMark,
                  selected: child.id === selectedId,
                  onSelect: () => setSelectedId(child.id)
                }))}
              />
            }
          />
        </div>
      }
      panel={
        <SubagentsPanel
          entries={entries}
          selectedId={selectedId}
          onSelect={setSelectedId}
          onBack={() => setSelectedId(undefined)}
        />
      }
    />
  )
}

/** Active and finished subagents alongside the chat Turn. */
export const subagentsTabList = defineFixture({
  render: () => <InteractiveGroupSplit />
})

/** Three finished rows without an empty active section. */
export const subagentsTabAllDone = defineFixture({
  render: () => (
    <SplitSessionFrame
      chat={
        <SessionTurn
          user={<UserMessage message={parentPrompts.several} />}
          bar={parentBars.severalSettled}
          work={
            <ChildWorkGroup
              items={severalSettled.map((child) => ({ child, providerMark: codexMark, onSelect: noop }))}
              defaultExpanded
            />
          }
          answer={<AssistantMessage message={parentAnswers.several} />}
          defaultExpanded
        />
      }
      panel={
        <SubagentsPanel
          entries={severalSettled.map((child) => ({ child, providerMark: codexMark, providerName: 'Codex', activity: exploreDoneActivity }))}
          onSelect={noop}
          onBack={noop}
        />
      }
    />
  )
})

/** A task name can look like a provider even when the child ran on a different model. */
export const subagentsTabModels = defineFixture({
  render: () => (
    <PanelFrame width={320}>
      <SubagentsPanel
        entries={[
          {
            child: { ...childWork.pingCompleted, title: 'Claude', model: 'GPT-6 Sol', effortLabel: 'High' },
            providerMark: codexMark,
            providerName: 'Codex'
          },
          {
            child: { ...childWork.pingFailed, id: 'pong', title: 'Pong Check', model: 'GPT-6 Luna', effortLabel: 'Medium' },
            providerMark: codexMark,
            providerName: 'Codex'
          }
        ]}
        onSelect={noop}
        onBack={noop}
      />
    </PanelFrame>
  )
})

/** Short task names remain distinct when several children share a model. */
export const subagentsTabTasks = defineFixture({
  render: () => (
    <PanelFrame width={320}>
      <SubagentsPanel
        entries={([
          ['Claude quota audit', '1m 20s', 'GPT-6 Sol', 'High'],
          ['Provider usage analysis', '1m 47s', 'GPT-6 Luna', 'Medium'],
          ['Automatic request check', '1m 28s', 'GPT-6 Sol', 'High']
        ] as const).map(([title, elapsedLabel, model, effortLabel]) => ({
          child: { id: title, title, state: 'completed', elapsedLabel, model, effortLabel },
          providerMark: codexMark,
          providerName: 'Codex'
        }))}
        onSelect={noop}
        onBack={noop}
      />
    </PanelFrame>
  )
})

/** CS11: the foreground and background children have both returned their own results. */
export const subagentsTabReportedResults = defineFixture({
  render: () => (
    <PanelFrame width={480}>
      <SubagentsPanel
        entries={[
          {
            child: {
              id: 'ping',
              title: 'Ping',
              state: 'completed',
              elapsedLabel: '1s',
              result: 'The reader stops at line 88.'
            },
            providerMark: claudeMark,
            providerName: 'Claude Code'
          },
          {
            child: {
              id: 'pong',
              title: 'Pong',
              state: 'completed',
              elapsedLabel: '2s',
              result: 'Two pause tests are flaky.'
            },
            providerMark: claudeMark,
            providerName: 'Claude Code'
          }
        ]}
        onSelect={noop}
        onBack={noop}
      />
    </PanelFrame>
  )
})

/**
 * After the Turn (GEN-319, owner's request of 2026-12-22): its running children share one folded
 * header above the reply, and its unfinished task list stays last with the current step at work.
 * Below, the same Turn with the group opened and the list folded.
 */
export const severalAfterTurn = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col gap-12">
        {[false, true].map((opened) => (
          <SessionTurn
            key={String(opened)}
            user={<UserMessage message={parentPrompts.several} />}
            bar={parentBars.severalSettled}
            work={null}
            kept={
              <ChildWorkGroup
                items={afterTurn.children.map((child) => ({ child, providerMark: codexMark, onSelect: noop }))}
                defaultExpanded={opened}
              />
            }
            answer={<AssistantMessage message={afterTurn.answer} />}
            footer={<TaskList list={afterTurn.tasks} working defaultExpanded={!opened} />}
          />
        ))}
      </div>
    </ChatFrame>
  )
})

/** Drilled into a subagent from the group: `←` returns to the `Active` / `Done` list. */
export const severalChildren = defineFixture({
  render: () => <InteractiveGroupSplit initialSelectedId={severalLive[0]!.id} />
})

/** Waiting for approval: compact row with orange lock + shared approval card naming the child. */
export const waitingForApproval = defineFixture({
  render: () => (
    <SplitSessionFrame
      tabTitle={childWork.pingWaiting.title}
      chat={
        <div className="flex flex-col gap-6">
          <SessionTurn
            user={<UserMessage message={parentPrompts.codex} />}
            bar={parentBars.waiting}
            work={<ChildWorkRow child={childWork.pingWaiting} providerMark={codexMark} selected onSelect={noop} />}
          />
          <ApprovalCard
            request={{ ...childApproval, title: childRequestTitle(childWork.pingWaiting.title, childApproval.title) }}
            onChoose={noop}
          />
        </div>
      }
      panel={
        <ChildWorkPanel
          child={childWork.pingWaiting}
          providerMark={codexMark}
          onBack={noop}
          activity={
            <>
              <ToolRun run={pingActivity.waiting} />
              <AwaitingRequestRow kind="approval" title={`${childApproval.title} ${childApproval.subject}`} />
            </>
          }
        />
      }
    />
  )
})

/** Waiting for answer: compact row with orange question mark + shared question card naming the child. */
export const awaitingAnswer = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.claude} />}
        bar={parentBars.waiting}
        work={<ChildWorkRow child={childWork.exploreAsking} providerMark={claudeMark} onSelect={noop} />}
      />
      <div className="pt-6">
        <QuestionCard
          questions={[
            {
              id: 'req-child-q',
              // A child's question names the child in its title, as its approval does.
              prompt: childRequestTitle(childWork.exploreAsking.title, 'Include test helpers in the reader trace?'),
              options: [
                { id: 'prod', label: 'Production code only' },
                { id: 'all', label: 'Include test helpers' }
              ],
              allowFreeText: true,
              multiSelect: false,
              optional: false
            }
          ]}
          onSubmit={noop}
          onCancel={noop}
        />
      </div>
    </ChatFrame>
  )
})

/** Delegated child on another provider (GEN-69): same compact row + Open Session in the right side panel. */
export const delegatedChild = defineFixture({
  render: () => (
    <SplitSessionFrame
      tabTitle={childWork.delegatedReview.title}
      chat={
        <SessionTurn
          user={<UserMessage message={parentPrompts.delegated} />}
          bar={parentBars.working}
          work={
            <ChildWorkRow child={childWork.delegatedReview} providerMark={delegatedMark} selected onSelect={noop} />
          }
        />
      }
      panel={
        <ChildWorkPanel
          child={childWork.delegatedReview}
          providerMark={delegatedMark}
          activity={<ToolRun run={reviewActivity} defaultExpanded />}
          onBack={noop}
          onOpenSession={noop}
        />
      }
    />
  )
})

/** Narrow column: a real narrow chat column, where status and progress stay below the title. */
export const narrowColumn = defineFixture({
  render: () => (
    <div className="w-90 bg-chat-canvas px-4 py-6 text-chat-foreground">
      <div className="flex flex-col gap-2">
        <ChildWorkRow child={childWork.pingLongNarrow} providerMark={codexMark} />
        <ChildWorkRow child={childWork.delegatedLongNarrow} providerMark={delegatedMark} />
        <ChildWorkRow child={childWork.pingWaiting} providerMark={codexMark} />
        <ChildWorkRow child={childWork.pingFailed} providerMark={codexMark} />
      </div>
    </div>
  )
})

const deliveredMarks = { claude: claudeMark, codex: codexMark }

/** The Turn that delegated the three tasks, settled above their delivery. */
function DeliveryChat({ opening }: { opening: ReactNode }) {
  return (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={deliveryConversation.prompt} />}
        bar={deliveryConversation.launchBar}
        work={null}
        answer={<AssistantMessage message={deliveryConversation.launchAnswer} />}
      />
      <SessionTurn
        user={opening}
        bar={deliveryConversation.deliveryBar}
        work={null}
        answer={<AssistantMessage message={deliveryConversation.deliveryAnswer} />}
      />
    </ChatFrame>
  )
}

const deliveredLines = deliveredTasks.map(({ provider, ...child }) => (
  <ChildWorkEndLine key={child.id} child={child} providerMark={deliveredMarks[provider]} onSelect={noop} />
))

/**
 * One Turn delivers three delegated tasks (GEN-69): one end line per task, stacked as the app opens
 * the delivery Turn, each opening its child in the Subagents tab. The owner chose this, A, over one
 * header for them all on 2026-12-08.
 */
export const deliveryStackedA = defineFixture({
  render: () => <DeliveryChat opening={<>{deliveredLines}</>} />
})

/**
 * The Turn a delegated child's Request notice started (GEN-69): the child's line says what it
 * asked, neutral and in the past with no state on its mark, in place of the message its parent's
 * agent was sent; it opens the child in the Subagents tab. A child no longer listed leaves the
 * same words as a plain line.
 */
export const requestNotice = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={deliveryConversation.prompt} />}
        bar={deliveryConversation.launchBar}
        work={null}
        answer={<AssistantMessage message={deliveryConversation.launchAnswer} />}
      />
      <SessionTurn
        user={
          <ChildWorkEndLine
            child={{ ...deliveredTasks[0]!, state: 'running' }}
            asked="approval"
            providerMark={claudeMark}
            onSelect={noop}
          />
        }
        bar={requestNoticeConversation.noticeBar}
        work={null}
        answer={<AssistantMessage message={requestNoticeConversation.noticeAnswer} />}
      />
      <SessionTurn
        user={<PlainNotice>{childWorkAskedLine(deliveredTasks[2]!.title, 'question')}</PlainNotice>}
        bar={requestNoticeConversation.noticeBar}
        work={null}
        answer={<AssistantMessage message={requestNoticeConversation.questionAnswer} />}
      />
    </ChatFrame>
  )
})

/**
 * One Turn in which a delegated child reports on the way and ends while its parent works
 * (GEN-69, D-79): only what the parent's agent received leaves a line, in the work where it
 * received it. A Request the child opens shows on its row and in the dock alone.
 */
function ChildEventsTurn({ phase }: { phase: 'working' | 'folded' | 'opened' }) {
  const settled = phase !== 'working'
  return (
    <SessionTurn
      user={<UserMessage message={childEvents.prompt} />}
      bar={settled ? childEvents.settledBar : childEvents.workingBar}
      work={
        <>
          <ChildWorkRow
            child={settled ? childEvents.completed : childEvents.running}
            providerMark={claudeMark}
            onSelect={noop}
          />
          <ToolRun run={childEvents.readRun} />
          <ToolRun run={childEvents.editRun} />
          <ChildWorkEndLine
            child={childEvents.running}
            reported={childEvents.report}
            providerMark={claudeMark}
            onSelect={noop}
          />
          {settled ? (
            <>
              <ToolRun run={childEvents.testRun} />
              <ChildWorkEndLine child={childEvents.completed} providerMark={claudeMark} onSelect={noop} />
            </>
          ) : null}
        </>
      }
      answer={settled ? <AssistantMessage message={childEvents.answer} /> : undefined}
      defaultExpanded={phase === 'opened'}
    />
  )
}

/**
 * The lines a delegated child's events leave in its parent's working Turn, the owner's choice C
 * of 2026-12-08 over a line for every event (in the work, or kept below it): a report on one
 * line and the end, each opening the child in the Subagents tab. A report its parent's provider
 * refused or never confirmed says so in the same place.
 */
export const eventLinesReceivedC = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="While the Turn works">
        <ChildEventsTurn phase="working" />
      </Labeled>
      <Labeled name="Settled, its work folded">
        <ChildEventsTurn phase="folded" />
      </Labeled>
      <Labeled name="Settled, its work opened">
        <ChildEventsTurn phase="opened" />
      </Labeled>
      <Labeled name="A report that did not arrive, or may not have">
        <ChildWorkEndLine
          child={childEvents.running}
          reported={childEvents.report}
          reportDelivery="failed"
          providerMark={claudeMark}
          onSelect={noop}
        />
        <ChildWorkEndLine
          child={childEvents.running}
          reported={childEvents.report}
          reportDelivery="uncertain"
          providerMark={claudeMark}
          onSelect={noop}
        />
      </Labeled>
    </ChatFrame>
  )
})
