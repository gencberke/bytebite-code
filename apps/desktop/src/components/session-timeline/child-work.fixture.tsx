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
import { AssistantMessage } from './assistant-message'
import { ChildWorkPanel, SubagentsPanel, type SubagentListEntry } from './child-work-panel'
import { ChildWorkEndLine, ChildWorkGroup, ChildWorkMark, ChildWorkMessage, ChildWorkRow } from './child-work-row'
import {
  childApproval,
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
  researcherActivity,
  reviewActivity,
  severalLive,
  severalSettled
} from './child-work-samples'
import { childRequestTitle, childWorkGroupCounts } from './child-work-wording'
import { DisclosureRow } from './disclosure-row'
import { SessionTurn } from './session-turn'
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
        <Labeled name="Active (running with stationary WorkingRing, waiting with orange dot)">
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

/** Interactive split view: `Subagents` tab list (`Active · 2` / `Done · 1`), clicking any row drills into detail with `←` back. */
function InteractiveGroupSplit({ initialSelectedId }: { initialSelectedId?: string }) {
  const [selectedId, setSelectedId] = useState<string | undefined>(initialSelectedId)
  const entries: SubagentListEntry[] = severalLive.map((child) => ({
    child,
    providerMark: codexMark,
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

/** Right panel `Subagents` tab showing `Active · 2` and `Done · 1` list alongside the chat Turn. */
export const subagentsTabList = defineFixture({
  render: () => <InteractiveGroupSplit />
})

/** Right panel `Subagents` tab showing `Active · 0` ("No active subagents") and `Done · 3`. */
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
          entries={severalSettled.map((child) => ({ child, providerMark: codexMark, activity: exploreDoneActivity }))}
          onSelect={noop}
          onBack={noop}
        />
      }
    />
  )
})

/** Drilled into a subagent from the group: `←` returns to the `Active` / `Done` list. */
export const severalChildren = defineFixture({
  render: () => <InteractiveGroupSplit initialSelectedId={severalLive[0]!.id} />
})

/** Waiting for approval: compact row with orange dot + shared approval card naming the child. */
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

/** Waiting for answer: compact row with orange dot + shared question card naming the child. */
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
          onOpenSession={noop}
        />
      }
    />
  )
})

/** Narrow column: a real narrow chat column, where the title keeps its room and progress drops. */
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
 * Pending (GEN-69): one Turn delivers three delegated tasks. A: one end line per task, stacked as the
 * app opens the delivery Turn today, each opening its child in the Subagents tab.
 */
export const deliveryStackedA = defineFixture({
  render: () => <DeliveryChat opening={<>{deliveredLines}</>} />
})

/** Drawn by fixture support: B's header, in the shape of a group of children launched together. */
function DeliveredGroup() {
  const [expanded, setExpanded] = useState(true)
  const counts = childWorkGroupCounts(deliveredTasks)
  return (
    <div className="flex flex-col">
      <DisclosureRow inline expanded={expanded} onToggle={() => setExpanded(!expanded)}>
        <ChildWorkMark state="failed" />
        <span className="shrink-0">{deliveredTasks.length} delegated tasks ended</span>
        {counts ? <span className="min-w-0 truncate text-xs">· {counts}</span> : null}
      </DisclosureRow>
      {expanded ? (
        <div className="ml-3 flex flex-col border-l border-chat-code-border pl-3">{deliveredLines}</div>
      ) : null}
    </div>
  )
}

/**
 * Pending (GEN-69): B, the same delivery under one header, as children launched together are
 * grouped: the count and what needs a look, then the end lines on the nesting rail.
 */
export const deliveryGroupedB = defineFixture({
  render: () => <DeliveryChat opening={<DeliveredGroup />} />
})
