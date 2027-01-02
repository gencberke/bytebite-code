import { ForkReply, ForkLink, InheritedHistory } from './session-fork'
import { historyEdges } from '@/app/history-window'
import { Fragment, memo, useSyncExternalStore, useMemo, type ReactNode } from 'react'
import type { SelectedSessionView, SessionController } from '@/app/session-controller'
import { WorkspaceSessionNotice } from '@/components/session-list/workspace-session-notice'
import { AwaitingRequestRow } from '@/components/session-requests/awaiting-request-row'
import { questionFallbackTitle } from '@/components/session-requests/request-wording'
import { LiveTaskList, tasksComplete } from '@/components/session-timeline/task-list'
import { activityDateLabel } from '@/components/session-list/session-list-wording'
import { DayLine } from '@/components/session-timeline/day-line'
import { RecoveryNotice } from '@/components/session-timeline/recovery-notice'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import { TurnActivityLine } from '@/components/session-timeline/turn-activity-line'
import { turnStoppingLabel } from '@/components/session-timeline/turn-wording'
import type { HistoryItem } from '@/generated/contracts'
import { turnTaskList } from './conversation-mapping'
import { localDayStart } from './activity-sections'
import { useTodayStart } from './use-today-start'
import { SessionBackgroundTasks, subscribeToNothing } from './session-background-tasks'
import { HistoryTurn } from './history-turn'
import { limitNoticeChangesAtMs, limitNoticeView } from './limit-notice-mapping'
import type { ModelLabel } from './model-labels'
import { awaitingQuestionTitle, awaitingTitle } from './request-mapping'
import { LatestSteer, SteerAttachments } from './steer-mapping'
import { SubagentNavigation, childWaitingKey, childWaitingOf } from './child-work-mapping'
import { SessionSubagentsProvider, SettledTaskList } from './subagent-lines'
import { SessionArchiveWait } from './session-archive-wait'
import { providerMark } from './provider-mapping'
import { ProviderMark } from '@/components/session-list/provider-mark'
import type { shownBlock } from './session-composer'

/** The open Session's questions to the reader. */
export type SessionQuestions = NonNullable<SelectedSessionView['conversation']>['questions']

/** A provider's harness mark: the Session's own, or a delegated child's (GEN-69). */
function markOf(provider: string) {
  return <ProviderMark provider={providerMark(provider)} />
}

/** The open Session's timeline: its notices and its Turns, each with what waits on the reader. */
export const OpenSessionTimeline = memo(function OpenSessionTimeline({
  controller,
  view,
  notices,
  managed,
  modelLabel,
  questions,
  block,
  savedMessageAttachments,
  onOpenChanges,
  onOpenSubagent,
  selectedSubagentId
}: {
  controller: SessionController
  view: SelectedSessionView
  notices: ReactNode
  managed: boolean
  modelLabel: ModelLabel
  questions: SessionQuestions
  block: ReturnType<typeof shownBlock>
  onOpenChanges?: () => void
  /** Opens the Subagents tab on a child, or on its list (GEN-308). */
  onOpenSubagent?: (childItemId?: string) => void
  /** The child the Subagents tab shows. */
  selectedSubagentId?: string
  savedMessageAttachments: (message: HistoryItem, inheritedFrom?: string) => ReactNode
}) {
  const { restartContinuation, error } = view
  const session = view.control?.summary
  useSyncExternalStore(controller.subscribe, () =>
    controller
      .read()
      .snapshot?.providerChecks.some(
        (check) => check.providerInstance === session?.providerInstance && check.capabilities.fork
      )
  )
  const page = view.timeline?.turns
  useSyncExternalStore(page?.subscribe ?? subscribeToNothing, () => page?.version())
  const turns = page?.entries() ?? []
  const continuedTasks = new Set<string>()
  // Older Claude histories saved empty child notifications after a limited Turn.
  const afterLimit = new Set<string>()
  let limited = false
  for (const turn of turns) {
    if (
      limited &&
      turn.origin === 'provider' &&
      turn.backgroundTaskId &&
      turn.status === 'completed' &&
      turn.itemCount === turn.noticeCount &&
      !turn.progress?.usage
    )
      afterLimit.add(turn.id)
    else limited = !!turn.limit
    if (turn.origin === 'provider' && turn.backgroundTaskId) continuedTasks.add(turn.backgroundTaskId)
  }
  // Turns say only their time, so a new day is named, and so is the first when it is not today
  // or when it follows the Turns a fork inherited, which have no day lines.
  const todayStart = useTodayStart()
  const days = new Map<string, string>()
  const opening = page && !historyEdges(page).first?.hasOlder
  turns.forEach((turn, index) => {
    const day = localDayStart(turn.startedAtMs)
    const before = turns[index - 1]
    if (before ? localDayStart(before.startedAtMs) !== day : opening && (day < todayStart || session?.fork))
      days.set(turn.id, activityDateLabel(day, todayStart))
  })
  const latest = view.control?.latestTurn
  if (latest?.origin === 'provider' && latest.backgroundTaskId) continuedTasks.add(latest.backgroundTaskId)
  const steerItem = view.work?.steer?.itemId
  const steerReason = view.work?.steer?.reason
  const latestSteer = useMemo(
    () => (steerItem ? { itemId: steerItem, reason: steerReason } : undefined),
    [steerItem, steerReason]
  )
  const pendingRequests = view.workEndedUnsaved ? undefined : view.control?.pendingRequests
  const provider = session?.provider ?? ''
  // Keyed by what children wait on, so an unrelated control update keeps every line as it is.
  const waitingKey = childWaitingKey(pendingRequests ?? [], view.workEndedUnsaved ? [] : session?.childRequests)
  const waiting = useMemo(() => childWaitingOf(waitingKey), [waitingKey])
  const navigation = useMemo(
    () => ({
      waiting,
      provider,
      providerMark: markOf(provider),
      markOf,
      open: onOpenSubagent,
      selectedChildId: selectedSubagentId
    }),
    [waiting, provider, onOpenSubagent, selectedSubagentId]
  )
  const timeline = view.timeline
  // A request to archive once the delegated tasks end shows after the Turn it was asked at, and its
  // end stays there; one whose Turn is not in view waits at the end of the conversation (GEN-69).
  const archiveWait = session?.archiveWait
  const archiveWaitAt =
    archiveWait && turns.some((row) => row.id === archiveWait.turnId) ? archiveWait.turnId : undefined
  const archiveWaitLine = archiveWait ? (
    <SessionArchiveWait
      wait={archiveWait}
      running={session.runningDelegatedTasks ?? 0}
      onCancel={() => void controller.cancelArchiveWait(session.id)}
    />
  ) : null
  return (
    <SessionBackgroundTasks.Provider value={controller}>
      <SteerAttachments.Provider value={savedMessageAttachments}>
        <LatestSteer.Provider value={latestSteer}>
          <SubagentNavigation.Provider value={navigation}>
            {notices}
            {session && managed && !session.projectId ? <WorkspaceSessionNotice workspace={session.workspace} /> : null}
            {timeline ? (
              <>
                {session?.fork && !historyEdges(timeline.turns).first?.hasOlder ? (
                  <InheritedHistory
                    key={session.id}
                    controller={controller}
                    lineage={session.fork}
                    visited={new Set([session.id])}
                    savedMessageAttachments={savedMessageAttachments}
                    epoch={timeline.scope.epoch}
                    modelLabel={modelLabel}
                  />
                ) : null}
                <SessionSubagentsProvider history={timeline}>
                  {turns.map((row) => {
                    // Saved status can outlive the runtime after a write fault.
                    const active = (row.status === 'working' || row.status === 'stopping') && !view.workEndedUnsaved
                    const pending = view.workEndedUnsaved
                      ? []
                      : (view.control?.pendingRequests.filter(
                          (request) => request.turnId === row.id && !request.question
                        ) ?? [])
                    const pendingQuestions = view.workEndedUnsaved
                      ? []
                      : questions.filter((request) => request.turnId === row.id && request.status === 'pending')
                    const tasks = turnTaskList(
                      active ? (view.conversation?.progress[row.id] ?? row.progress)?.tasks : row.progress?.tasks
                    )
                    const settledTasks = !active && tasks ? <SettledTaskList turnId={row.id} list={tasks} /> : null
                    // Unfinished steps of the latest Turn stay last in the conversation, as the live list does.
                    const tasksStayLast = !!tasks && row.id === latest?.id && !tasksComplete(tasks)
                    const recovery = restartContinuation?.turnId === row.id ? restartContinuation : undefined
                    return (
                      <Fragment key={row.id}>
                        {days.has(row.id) ? <DayLine label={days.get(row.id)!} /> : null}
                        <HistoryTurn
                          replyActions={
                            controller.canFork(session, row) ? (
                              <ForkReply controller={controller} turn={row} />
                            ) : undefined
                          }
                          history={timeline}
                          turn={row}
                          afterLimit={afterLimit.has(row.id)}
                          onOpenChanges={onOpenChanges}
                          active={active}
                          wait={active && session?.subagentWait?.turnId === row.id ? session.subagentWait : undefined}
                          creatingWorktree={
                            active && row.id === latest?.id && session?.worktree?.state === 'provisioning'
                          }
                          continuedTasks={continuedTasks}
                          modelLabel={modelLabel}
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
                                  multiple={request.questions.length > 1}
                                  title={awaitingQuestionTitle(request, questionFallbackTitle)}
                                />
                              ))}
                              {/* A working Turn says so only in its line above the work (owner, 2026-11-27). */}
                              {active && row.status === 'stopping' && !pending.length && !pendingQuestions.length ? (
                                <TurnActivityLine label={turnStoppingLabel} />
                              ) : null}
                            </>
                          }
                          lastTasks={
                            active && tasks ? (
                              <LiveTaskList list={tasks} foldId={row.id} />
                            ) : tasksStayLast ? (
                              settledTasks
                            ) : null
                          }
                          savedTasks={tasksStayLast ? null : settledTasks}
                          onTryAgain={
                            !block && !view.workEndedUnsaved && controller.canTryAgain(row)
                              ? () => void controller.tryAgain(row)
                              : undefined
                          }
                          limit={
                            row.status === 'failed' && row.limit
                              ? {
                                  view: (nowMs) => limitNoticeView(row, session, nowMs),
                                  changesAtMs: (nowMs) => limitNoticeChangesAtMs(row, session, nowMs),
                                  onResume: () => void controller.resumeLimited(row.sessionId, row.id),
                                  onArm: () => void controller.setLimitAutoResume(row.sessionId, row.id, true),
                                  onCancel: () => void controller.setLimitAutoResume(row.sessionId, row.id, false)
                                }
                              : undefined
                          }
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
                        {row.id === archiveWaitAt ? archiveWaitLine : null}
                        {session?.forkMarkers
                          ?.filter((marker) => marker.afterPosition === row.position)
                          .map((marker) => (
                            <ForkLink key={marker.forkId} id={marker.forkId} controller={controller} />
                          ))}
                      </Fragment>
                    )
                  })}
                  {archiveWaitAt === undefined && archiveWait?.state.kind === 'waiting' ? archiveWaitLine : null}
                </SessionSubagentsProvider>
              </>
            ) : null}
            {error ? <ActionErrorNotice error={error} onDismiss={controller.dismissError} /> : null}
          </SubagentNavigation.Provider>
        </LatestSteer.Provider>
      </SteerAttachments.Provider>
    </SessionBackgroundTasks.Provider>
  )
})
