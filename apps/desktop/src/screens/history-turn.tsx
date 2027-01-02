import { FindSelection } from '@/components/session-search/find-highlight'
import { useContext, useRef, useSyncExternalStore, type ReactNode } from 'react'
import type { SessionHistoryState } from '@/app/session-history-state'
import type { SubagentWait, TurnOverview } from '@/generated/contracts'
import { TurnFiles } from '@/components/session-timeline/turn-files'
import { TurnChangesLine } from '@/components/session-timeline/turn-changes-line'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { PlainNotice } from '@/components/session-timeline/notice-row'
import { TurnOutcomeNotice } from '@/components/session-timeline/state-notices'
import { limitAutomaticOpening } from '@/components/session-timeline/limit-notice-wording'
import { usePresentationTimeUntilChange } from '@/lib/presentation-clock'
import { LimitNotice } from '@/components/session-timeline/limit-notice'
import type { LimitNoticeActions, LimitNoticeView } from '@/components/session-timeline/limit-notice-view'
import { HistoryContent } from '@/components/session-timeline/history-content'
import { AnswerReplySlot, ReplyPlacement } from '@/components/session-timeline/reply-placement'
import { useHistoryText } from '@/app/use-history-text'
import { HistoryMessage, HistoryReply } from './history-messages'
import { HistoryCollection } from './history-collection'
import {
  useTurnNotices,
  limitEcho,
  HistoryLaunches,
  HistoryNotices,
  HistoryOpeningNotice,
  HistoryPlans,
  HistoryWaitMessage,
  HistoryWork,
  KeptBackgroundTasks,
  type LaunchGroups
} from './history-work'
import { SessionBackgroundTaskEnd, StandaloneBackgroundTaskEnds } from './session-background-tasks'
import { HistoryReceipts } from './history-receipts'
import {
  ChildRequestLine,
  DelegatedEndLines,
  SessionSubagentIds,
  SessionSubagents,
  SessionChildTasks,
  SubagentLines,
  SubagentEndLine
} from './subagent-lines'
import { turnTokens } from './conversation-mapping'
import { turnChangesView, turnFilesView } from './turn-changes-mapping'
import { automaticCompaction } from './compaction-notice-mapping'

const noContinuedTasks: ReadonlySet<string> = new Set()

/** The limit notice's view at a given time and when it next changes by itself, with its actions. */
export type LimitSlot = {
  view(nowMs: number): LimitNoticeView | undefined
  changesAtMs(nowMs: number): number | undefined
} & LimitNoticeActions

/**
 * The limit notice follows the clock, so its wording and Resume at reset change at the reset. It
 * wakes only when its view changes, not every second: most notices stay mounted for hours.
 */
export function LiveLimitNotice({ limit }: { limit: LimitSlot }) {
  const view = limit.view(usePresentationTimeUntilChange(limit.changesAtMs))
  return view ? <LimitNotice {...limit} view={view} /> : null
}

type HistoryTurnProps = Parameters<typeof FullHistoryTurn>[0]

export function HistoryTurn(props: HistoryTurnProps) {
  const { turn } = props
  if (
    turn.origin === 'provider' &&
    turn.backgroundTaskId &&
    turn.modelProvider.preview === 'Claude' &&
    (props.limit || (props.afterLimit && turn.status === 'completed')) &&
    turn.openingNotice &&
    turn.itemCount === turn.noticeCount &&
    turn.noticeCount <= 2 &&
    !turn.requestCount &&
    !turn.progress?.tasks &&
    !turn.progress?.usage &&
    !turn.hasUnfinishedContent &&
    (!turn.changes || turn.changes.status === 'unavailable')
  ) {
    return <ChildNotification {...props} />
  }
  return <FullHistoryTurn {...props} />
}

function ChildNotification(props: HistoryTurnProps) {
  const { history, turn, limit } = props
  const tasks = useContext(SessionChildTasks)
  const list = useContext(SessionSubagents)
  const children = useSyncExternalStore(list.subscribe, list.entries)
  const notices = useTurnNotices(history, turn)
  const source = children.find((item) => tasks.get(item.id)?.id === turn.backgroundTaskId)
  useSyncExternalStore(notices.subscribe, notices.version)
  if (limit && source?.subagent?.state !== 'failed') return <FullHistoryTurn {...props} />
  // These one- or two-notice turns fit on the first page. Keep loading and Retry
  // in the collection, but never put a whole turn inside its notice range.
  const rows = notices.entries()
  if (rows.length !== turn.noticeCount) return <HistoryCollection page={notices}>{() => null}</HistoryCollection>
  const extra = rows.find((item) => item.id !== turn.openingNotice?.id)
  if (!limit && props.afterLimit && extra?.text.complete && extra.text.preview === 'Claude completed without a reply.')
    return null
  if (!limit || !source || (extra && !limitEcho(turn, extra))) return <FullHistoryTurn {...props} />
  const siblings = children.filter(
    (item) => item.turnId === source.turnId && item.subagent?.state === 'failed' && tasks.has(item.id)
  )
  return (
    <div
      data-session-id={turn.sessionId}
      data-turn-id={turn.id}
      data-turn-status={turn.status}
      data-turn-origin={turn.origin}
      data-inherited={props.inherited || undefined}
    >
      <SubagentLines items={siblings} defaultExpanded={false} />
      <LiveLimitNotice limit={limit} />
      {props.kept}
    </div>
  )
}

function FullHistoryTurn({
  history,
  turn,
  active,
  modelLabel,
  attachments,
  continuedTasks = noContinuedTasks,
  workFooter,
  lastTasks,
  savedTasks,
  kept,
  limit,
  onTryAgain,
  inherited,
  replyActions,
  creatingWorktree = false,
  onOpenChanges,
  wait
}: {
  history: SessionHistoryState
  afterLimit?: boolean
  turn: TurnOverview
  active: boolean
  modelLabel(id: string): string
  attachments?: ReactNode
  continuedTasks?: ReadonlySet<string>
  workFooter?: ReactNode
  /** A task list below everything else in the Turn. */
  lastTasks?: ReactNode
  /** A task list that folds with the work. */
  savedTasks?: ReactNode
  kept?: ReactNode
  /** A Turn stopped at a usage limit shows the limit notice in place of its failure notice. */
  limit?: LimitSlot
  /** Sends a failed Turn's message again. */
  onTryAgain?: () => void
  inherited?: boolean
  replyActions?: ReactNode | ((text: string) => ReactNode)
  /** The Session's new worktree is being made; the agent starts after it. */
  creatingWorktree?: boolean
  onOpenChanges?: () => void
  /** The open Turn's agent waits for its subagents, or went on after it did. */
  wait?: SubagentWait
}) {
  const launchGroups = useRef<LaunchGroups>(new Set()).current
  const match = useContext(FindSelection)
  const subagents = useContext(SessionSubagentIds)
  const sequence = history.turns.sequenceFor(turn.id) ?? 0
  const { status } = turn
  const unsettled = status === 'working' || status === 'stopping'
  const model = useHistoryText(history, turn.modelId, sequence)
  const error = useHistoryText(history, turn.error ?? turn.modelId, sequence, !!turn.error)
  const duration =
    turn.settledAtMs == null && unsettled && !active
      ? undefined
      : { startedAtMs: turn.startedAtMs, settledAtMs: turn.settledAtMs ?? null }
  const openingNotice = turn.openingNotice ? (
    <HistoryOpeningNotice history={history} item={turn.openingNotice} sequence={sequence} />
  ) : undefined
  const final = turn.finalAssistantMessage
  // A compaction's notice tells how it ended, failure and stop included (GEN-73).
  const hasOutcome = !turn.compaction && !unsettled && (turn.hasUnfinishedMessageContent || !!turn.error || !!limit)
  const answer = final ? (
    <HistoryReply
      history={history}
      item={final}
      sequence={sequence}
      active={false}
      showControls
      inherited={inherited}
      actions={replyActions}
    />
  ) : undefined
  // The app's own compaction is its notice alone: no message and no Turn line (GEN-73).
  if (automaticCompaction(turn.compaction) && openingNotice)
    return (
      <div
        data-session-id={history.scope.sessionId}
        data-turn-id={turn.id}
        data-inherited={inherited || undefined}
        data-turn-status={status}
        data-turn-origin={turn.origin}
      >
        {openingNotice}
      </div>
    )
  const automatic = turn.limitContinuation?.automatic ? <PlainNotice>{limitAutomaticOpening}</PlainNotice> : null
  return (
    <ReplyPlacement scope={history.scope} turnId={turn.id} answerId={final?.id} answer={answer}>
      <div
        data-session-id={history.scope.sessionId}
        data-turn-id={turn.id}
        data-inherited={inherited || undefined}
        data-turn-status={status}
        data-turn-origin={turn.origin}
      >
        <SessionTurn
          revealWork={
            match?.turnId === turn.id && match.itemId !== turn.userMessage?.id && match.itemId !== final?.id
              ? match.itemId
              : undefined
          }
          user={
            turn.userMessage?.childRequest && turn.userMessage.senderSessionId ? (
              // A delegated child's Request notice is not the user's message (GEN-69).
              <>
                <ChildRequestLine
                  senderSessionId={turn.userMessage.senderSessionId}
                  notice={turn.userMessage.childRequest}
                />
                {automatic}
              </>
            ) : turn.userMessage ? (
              <>
                <HistoryMessage
                  history={history}
                  item={turn.userMessage}
                  inherited={inherited}
                  sequence={sequence}
                  active={active}
                  attachments={attachments}
                />
                {automatic}
              </>
            ) : turn.origin === 'provider' && turn.delegatedTaskIds?.length ? (
              // A delivery Turn names each child whose result it delivers (GEN-69).
              <>
                <DelegatedEndLines taskIds={turn.delegatedTaskIds} fallback={openingNotice} />
                {automatic}
              </>
            ) : turn.origin === 'provider' && turn.backgroundTaskId ? (
              // A child's end that woke the agent names the child, never a background task (GEN-308).
              <SubagentEndLine
                taskId={turn.backgroundTaskId}
                fallback={
                  <SessionBackgroundTaskEnd
                    sessionId={history.scope.sessionId}
                    taskId={turn.backgroundTaskId}
                    fallback={openingNotice}
                  />
                }
              />
            ) : (
              openingNotice
            )
          }
          bar={{
            status,
            limited: !!limit,
            duration,
            model: model.text === undefined ? undefined : modelLabel(model.text),
            ...turnTokens(turn.progress?.usage),
            ...(creatingWorktree ? { phase: 'creatingWorktree' as const } : {})
          }}
          split={
            wait && {
              before: {
                status,
                phase: wait.resumedAtMs === undefined && status === 'working' ? 'waitingForSubagents' : 'beforeWait',
                duration: { startedAtMs: turn.startedAtMs, settledAtMs: wait.startedAtMs }
              },
              ...(wait.resumedAtMs === undefined
                ? {}
                : { current: { status, duration: { startedAtMs: wait.resumedAtMs, settledAtMs: null } } })
            }
          }
          launches={(shown) => (
            <>
              {shown && wait ? <HistoryWaitMessage history={history} turn={turn} before={wait.position} /> : null}
              <HistoryLaunches
                history={history}
                turn={turn}
                shown={shown}
                before={wait?.position}
                groups={launchGroups}
              />
            </>
          )}
          work={(open, line) => (
            <>
              <HistoryWork
                history={history}
                turn={turn}
                active={active}
                split={wait && { position: wait.position, open, line }}
                launchGroups={launchGroups}
              />
              <HistoryReceipts history={history} turn={turn} />
              {workFooter}
              {savedTasks}
            </>
          )}
          kept={
            <>
              {!active && (
                <KeptBackgroundTasks sessionId={history.scope.sessionId} turnId={turn.id} subagents={subagents} />
              )}
              <HistoryPlans history={history} turn={turn} />
              <HistoryNotices history={history} turn={turn} />
              {kept}
              {hasOutcome ? (
                <HistoryContent view={error} onRetry={error.retry}>
                  <TurnOutcomeNotice
                    status={status}
                    error={turn.error && !limit ? error.text : undefined}
                    failureDetail={turn.failureDetail}
                    unsavedContent={turn.hasUnfinishedMessageContent}
                    onTryAgain={onTryAgain}
                  />
                  {limit ? <LiveLimitNotice limit={limit} /> : null}
                </HistoryContent>
              ) : null}
            </>
          }
          footer={
            <>
              {!unsettled && (
                <StandaloneBackgroundTaskEnds
                  sessionId={history.scope.sessionId}
                  turn={turn}
                  continuedTasks={continuedTasks}
                  subagents={subagents}
                />
              )}
              {lastTasks}
            </>
          }
          changes={
            <>
              <TurnFiles files={turnFilesView(turn.changes)} />
              {onOpenChanges && <TurnChangesLine changes={turnChangesView(turn.changes)} onOpen={onOpenChanges} />}
            </>
          }
          answer={
            final ? (
              <AnswerReplySlot key={final.id} id={final.id}>
                {answer}
              </AnswerReplySlot>
            ) : undefined
          }
        />
      </div>
    </ReplyPlacement>
  )
}
