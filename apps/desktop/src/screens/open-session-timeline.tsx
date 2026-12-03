import { useMemo, type ReactNode } from 'react'
import type { SelectedSessionView, SessionController } from '@/app/session-controller'
import { useWindowFrame } from '@/app/window-frame'
import { WorkspaceSessionNotice } from '@/components/session-list/workspace-session-notice'
import { AwaitingRequestRow } from '@/components/session-requests/awaiting-request-row'
import { questionFallbackTitle } from '@/components/session-requests/request-wording'
import { ConversationArtifacts } from '@/components/session-timeline/conversation-artifacts'
import { PlainFlow } from '@/components/session-timeline/plain-flow'
import { RecoveryNotice } from '@/components/session-timeline/recovery-notice'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import { TurnActivityLine } from '@/components/session-timeline/turn-activity-line'
import { turnStoppingLabel } from '@/components/session-timeline/turn-wording'
import type { HistoryItem } from '@/generated/contracts'
import { turnTaskList, turnTokensLabel } from './conversation-mapping'
import { SessionBackgroundTasks } from './session-background-tasks'
import { HistoryTurn } from './history-turn'
import type { ModelLabel } from './model-labels'
import { awaitingTitle } from './request-mapping'
import { LatestSteer } from './steer-mapping'
import type { shownBlock } from './session-composer'

/** The open Session's questions to the reader. */
export type SessionQuestions = NonNullable<SelectedSessionView['conversation']>['questions']

/** The open Session's timeline: its notices and its Turns, each with what waits on the reader. */
export function OpenSessionTimeline({
  controller,
  view,
  notices,
  managed,
  modelLabel,
  questions,
  block,
  savedMessageAttachments,
  onOpenChanges
}: {
  controller: SessionController
  view: SelectedSessionView
  notices: ReactNode
  managed: boolean
  modelLabel: ModelLabel
  questions: SessionQuestions
  block: ReturnType<typeof shownBlock>
  onOpenChanges?: () => void
  savedMessageAttachments: (message: HistoryItem) => ReactNode
}) {
  const { restartContinuation, error } = view
  const session = view.control?.summary
  const turns = view.timeline?.turns.entries() ?? []
  const continuedTasks = new Set<string>()
  for (const turn of turns) {
    if (turn.origin === 'provider' && turn.backgroundTaskId) continuedTasks.add(turn.backgroundTaskId)
  }
  const latest = view.control?.latestTurn
  if (latest?.origin === 'provider' && latest.backgroundTaskId) continuedTasks.add(latest.backgroundTaskId)
  const steerItem = view.work?.steer?.itemId
  const steerReason = view.work?.steer?.reason
  const latestSteer = useMemo(
    () => (steerItem ? { itemId: steerItem, reason: steerReason } : undefined),
    [steerItem, steerReason]
  )
  // In the floating frame the Turns read on the art, 64px apart (`PlainFlow`); notices stay outside it.
  const floating = useWindowFrame() === 'floating'
  const turnRows = turns.map((row) => {
    // Saved status can outlive the runtime after a write fault.
    const active = (row.status === 'working' || row.status === 'stopping') && !view.workEndedUnsaved
    const pending = view.workEndedUnsaved
      ? []
      : (view.control?.pendingRequests.filter((request) => request.turnId === row.id && !request.question) ?? [])
    const pendingQuestions = view.workEndedUnsaved
      ? []
      : questions.filter((request) => request.turnId === row.id && request.status === 'pending')
    const artifacts = { tasks: active ? undefined : turnTaskList(row.progress?.tasks) }
    const recovery = restartContinuation?.turnId === row.id ? restartContinuation : undefined
    return (
      <HistoryTurn
        key={row.id}
        history={view.timeline!}
        turn={row}
        onOpenChanges={onOpenChanges}
        active={active}
        continuedTasks={continuedTasks}
        modelLabel={modelLabel}
        tokensLabel={turnTokensLabel(row.progress?.usage)}
        attachments={row.userMessage ? savedMessageAttachments(row.userMessage) : undefined}
        workFooter={
          <>
            {pending.map((request) => (
              <AwaitingRequestRow key={request.id} kind="approval" title={awaitingTitle(request)} />
            ))}
            {pendingQuestions.map((request) => (
              <AwaitingRequestRow
                key={request.id}
                kind="question"
                title={request.questions[0]?.prompt ?? questionFallbackTitle}
              />
            ))}
            {/* A working Turn says so only in its line above the work (owner, 2026-11-27). */}
            {active && row.status === 'stopping' && !pending.length && !pendingQuestions.length ? (
              <TurnActivityLine label={turnStoppingLabel} />
            ) : null}
          </>
        }
        artifacts={<ConversationArtifacts {...artifacts} />}
        kept={
          <>
            {recovery ? (
              <RecoveryNotice
                view={{
                  ...recovery,
                  canContinue: recovery.canContinue && !block,
                  reason: block?.kind === 'engine' ? block.reason : recovery.reason
                }}
                onContinue={() => void controller.continueRestart(row.sessionId, row.id)}
                onCancel={() => void controller.cancelRestart(row.sessionId, row.id)}
              />
            ) : null}
          </>
        }
      />
    )
  })
  return (
    <SessionBackgroundTasks.Provider value={controller}>
      <LatestSteer.Provider value={latestSteer}>
        {notices}
        {session && managed && !session.projectId ? <WorkspaceSessionNotice workspace={session.workspace} /> : null}
        {floating && turnRows.length ? <PlainFlow>{turnRows}</PlainFlow> : turnRows}
        {error ? <ActionErrorNotice error={error} /> : null}
      </LatestSteer.Provider>
    </SessionBackgroundTasks.Provider>
  )
}
