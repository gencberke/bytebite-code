import { memo, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import type { HistoryPageState } from '@/app/history-page-state'
import { historyGaps } from '@/app/history-window'
import { useHistoryChild } from './use-history-child'
import { HistoryEntry } from '@/components/session-timeline/history-content'
import { WorkReplySlot } from '@/components/session-timeline/reply-placement'
import type { BackgroundTask, HistoryItem, HistoryFileChange, TurnOverview } from '@/generated/contracts'
import type { SessionHistoryState } from '@/app/session-history-state'
import type { DeferredFileChangeView, ToolCallView } from '@/components/session-timeline/timeline-view'
import { useTimelineDetail } from '@/components/session-timeline/timeline-detail'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { ToolLine, ToolDetailContent } from '@/components/session-timeline/tool-line'
import {
  mcpCallTarget,
  toolCallDuration,
  toolCallPath,
  toolCallTarget,
  toolCallVerb,
  toolRunSummary
} from '@/components/session-timeline/tool-call-wording'
import { FileChangeCard } from '@/components/session-timeline/file-change-card'
import { useHistoryText } from '@/app/use-history-text'
import { HistoryContent } from '@/components/session-timeline/history-content'
import { HistoryMessage, HistoryReply } from './history-messages'
import { HistoryCollection, useHistoryRow } from './history-collection'
import { providerFileChange } from './timeline-mapping'
import { SessionBackgroundTaskRow, SessionBackgroundTasks, subscribeToNothing } from './session-background-tasks'
import { inlineCompaction } from './compaction-notice-mapping'
import { useQuestionReceipts } from './history-receipts'
import { isSteerItem } from './steer-mapping'
import { childRunning, delegatedTaskOf, pushedRequest, pushedResult, subagentWaitCall } from './child-work-mapping'
import { DelegatedEndLines, KeptSubagents, SubagentLines } from './subagent-lines'
import { useTurnLaunches } from './use-session-subagents'

const groupedTool = (item: HistoryItem) =>
  !!item.work &&
  (item.kind === 'tool' || item.kind === 'commandExecution' || item.kind === 'mcpToolCall' || item.kind === 'webSearch')

// Shell commands use the literal title as input. A structured target or
// intent is enough for the folded line, even when the command spans pages.
const commandItem = (item: HistoryItem) => item.kind === 'commandExecution' || item.work?.action?.kind === 'command'
const toolInput = (item: HistoryItem) => {
  if (!groupedTool(item)) return undefined
  const input = commandItem(item) ? item.work!.title : item.text
  return input.byteLength !== '0' ? input : undefined
}

function callHeader(item: HistoryItem, active: boolean, title = item.work?.title.preview ?? ''): ToolCallView {
  const status = item.work?.status
  const outcome = !status || status === 'unconfirmed' || (!active && status === 'running') ? 'unknown' : status
  const action = item.work?.action
  const fileCount = item.kind === 'fileChange' ? item.work?.changeCount : undefined
  const kind =
    action?.kind ??
    (item.kind === 'fileChange'
      ? 'edit'
      : item.kind === 'commandExecution'
        ? 'command'
        : item.kind === 'mcpToolCall'
          ? 'mcp'
          : item.kind === 'webSearch'
            ? 'web'
            : 'other')
  return {
    id: item.id,
    kind,
    status: outcome,
    verb: toolCallVerb(kind, outcome),
    target:
      kind === 'mcp'
        ? mcpCallTarget(toolCallTarget(action, title), item.text.complete ? item.text.preview : undefined)
        : toolCallTarget(action, title, fileCount),
    intent: action?.intent,
    path: toolCallPath(action, fileCount),
    // Only a command's own zero is news; a read or a listing that worked says enough.
    exitCode: kind === 'command' || action?.exitCode ? action?.exitCode : undefined,
    durationLabel: toolCallDuration(action?.durationMs)
  }
}
/**
 * A background command's call once it ended. The provider can report the call itself as done when
 * the command starts, so the task says how it really ended.
 */
function endedTaskHeader(item: HistoryItem, active: boolean, task: BackgroundTask): ToolCallView {
  const header = callHeader(item, active)
  const { state } = task
  if (state.kind !== 'ended') return header
  const status =
    state.reason === 'exited'
      ? state.exitCode == null
        ? 'unknown'
        : state.exitCode === 0
          ? 'succeeded'
          : 'failed'
      : state.reason === 'unknown'
        ? 'unknown'
        : 'interrupted'
  return { ...header, status, verb: toolCallVerb(header.kind, status) }
}

const FileChange = memo(function FileChange({
  history,
  file,
  sequence,
  refreshing
}: {
  history: SessionHistoryState
  file: HistoryFileChange
  sequence: number
  refreshing: boolean
}) {
  const path = useHistoryText(history, file.path, sequence)
  const kind = useHistoryText(history, file.change, sequence)
  const diff = useHistoryText(history, file.diff, sequence)
  const values = [path, kind, diff]
  const error = values.find((value) => value.error)?.error
  const pending = values.some((value) => value.pending)
  const current = useMemo(
    () =>
      path.text !== undefined && kind.text !== undefined && diff.text !== undefined && !pending && !error
        ? providerFileChange({ path: path.text, change: kind.text, diff: diff.text })
        : undefined,
    [path.text, kind.text, diff.text, pending, error]
  )
  const [accepted, setAccepted] = useState<DeferredFileChangeView>()
  useLayoutEffect(() => {
    if (current) setAccepted(current)
  }, [current])
  const display = current ?? accepted
  return (
    <HistoryContent view={{ pending, error }} onRetry={() => values.forEach((value) => value.retry())}>
      {display ? <FileChangeCard file={display} copyDisabled={refreshing || !current} /> : null}
    </HistoryContent>
  )
})

function Files({ history, item }: { history: SessionHistoryState; item: HistoryItem }) {
  const page = useHistoryChild(
    history,
    `changes:${item.id}`,
    () => history.changes(item.turnId, item.id),
    (expected) => history.releaseChanges(item.turnId, item.id, expected)
  )
  useSyncExternalStore(page.subscribe, page.version)
  const refresh = page.refreshing()
  return (
    <>
      <HistoryCollection page={page}>
        {(rows) =>
          rows.map((file) => (
            <HistoryEntry key={file.id} id={file.id}>
              <FileChange
                history={history}
                file={file}
                sequence={page.sequenceFor(file.id) ?? 0}
                refreshing={refresh.pending || !!refresh.error}
              />
            </HistoryEntry>
          ))
        }
      </HistoryCollection>
      {refresh.pending || refresh.error ? (
        <HistoryContent view={refresh} onRetry={() => void page.retryRefresh()} />
      ) : null}
    </>
  )
}
const Tool = memo(function Tool({
  history,
  item,
  sequence,
  active
}: {
  history: SessionHistoryState
  item: HistoryItem
  sequence: number
  active: boolean
}) {
  const work = item.work!
  const fileChange = item.kind === 'fileChange'
  const action = work.action
  const needsTitle = !fileChange && !action?.target && !action?.intent && action?.kind !== 'command'
  const title = useHistoryText(history, work.title, sequence, needsTitle)
  const header = callHeader(item, active, title.text)
  const input = toolInput(item)
  return (
    <HistoryContent view={title} onRetry={title.retry}>
      {!needsTitle || title.text !== undefined ? (
        <ToolLine
          call={header}
          hasContent={
            work.outputDeletedAtMs !== undefined || !!input || work.output.byteLength !== '0' || work.changeCount > 0
          }
          renderDetails={() => (
            <>
              <Output history={history} item={item} sequence={sequence} failed={header.status === 'failed'} />
              {work.changeCount ? <Files history={history} item={item} /> : null}
            </>
          )}
        />
      ) : null}
    </HistoryContent>
  )
})

function Output({
  history,
  item,
  sequence,
  failed
}: {
  history: SessionHistoryState
  item: HistoryItem
  sequence: number
  failed: boolean
}) {
  const work = item.work!
  const deleted = work.outputDeletedAtMs !== undefined
  const output = useHistoryText(history, work.output, sequence, !deleted, {
    completed: item.completed,
    deferAppend: true,
    live: !item.completed,
    livePrefix: !item.completed
  })
  const command = commandItem(item)
  const request = toolInput(item)
  const input = useHistoryText(history, request ?? item.text, sequence, !!request, {
    completed: item.completed,
    deferAppend: true
  })
  const current = output.text !== undefined && !output.pending && !output.error
  const droppedBytes = output.advancedOutputDroppedBytes ?? work.outputDroppedBytes
  const layoutKey = useMemo(
    () =>
      item.completed
        ? { view: history, id: work.output.textRef.id, revision: work.output.textRef.revision, dropped: droppedBytes }
        : undefined,
    [item.completed, history, work.output.textRef.id, work.output.textRef.revision, droppedBytes]
  )
  const accepted = useRef(0)
  useLayoutEffect(() => {
    if (current) accepted.current = droppedBytes
  }, [current, droppedBytes])
  return (
    <HistoryContent
      view={{ pending: output.pending || input.pending, error: output.error ?? input.error }}
      onRetry={() => {
        if (output.error) output.retry()
        if (input.error) input.retry()
      }}
    >
      {deleted || output.text !== undefined || input.text !== undefined ? (
        <ToolDetailContent
          command={command ? input.text : undefined}
          input={command ? undefined : input.text}
          outputDeleted={deleted}
          output={deleted ? undefined : output.text}
          failed={failed}
          outputDroppedBytes={deleted ? 0 : current ? droppedBytes : accepted.current}
          copyDisabled={!current}
          settledOutput={item.completed && current}
          layoutKey={layoutKey}
        />
      ) : null}
    </HistoryContent>
  )
}

function Item({
  history,
  item,
  sequence,
  active
}: {
  history: SessionHistoryState
  item: HistoryItem
  sequence: number
  active: boolean
}) {
  if (!item.work || item.kind === 'assistantMessage' || item.kind === 'reasoning')
    return <HistoryMessage history={history} item={item} sequence={sequence} active={active} rowPaced />
  if (item.kind === 'fileChange' && item.work.status === 'succeeded' && !item.work.changeCount) return null
  const header = callHeader(item, active)
  if (item.kind === 'fileChange')
    return (
      <div data-item-id={item.id} data-work-status={header.status}>
        {item.work.status === 'succeeded' && item.work.changeCount === 1 ? (
          <Files history={history} item={item} />
        ) : (
          <Tool history={history} item={item} sequence={sequence} active={active} />
        )}
      </div>
    )
  return (
    <div data-item-id={item.id} data-work-status={header.status}>
      <ToolRun
        run={{
          calls: [header],
          summary: toolRunSummary([header], header.status === 'running'),
          live: header.status === 'running'
        }}
        renderCalls={(expanded) =>
          expanded ? <Tool history={history} item={item} sequence={sequence} active={active} /> : null
        }
      />
    </div>
  )
}

/** A collection row that streamed content updates without waking its collection. */
const LiveItem = memo(function LiveItem({
  history,
  page,
  item,
  active
}: {
  history: SessionHistoryState
  page: HistoryPageState<HistoryItem>
  item: HistoryItem
  active: boolean
}) {
  const row = useHistoryRow(page, item)
  return <Item history={history} item={row.value} sequence={row.sequence} active={active} />
})

const LiveReply = memo(function LiveReply({
  history,
  page,
  item,
  active
}: {
  history: SessionHistoryState
  page: HistoryPageState<HistoryItem>
  item: HistoryItem
  active: boolean
}) {
  const reply = useMemo(
    () => <HistoryReply history={history} item={item} page={page} active={active} />,
    [history, item, page, active]
  )
  return <WorkReplySlot id={item.id}>{reply}</WorkReplySlot>
})
/** A notice or plan row: always a message, whatever its kind, as before it became live. */
const LiveMessage = memo(function LiveMessage({
  history,
  page,
  item
}: {
  history: SessionHistoryState
  page: HistoryPageState<HistoryItem>
  item: HistoryItem
}) {
  const row = useHistoryRow(page, item)
  return <HistoryMessage history={history} item={row.value} sequence={row.sequence} active={false} rowPaced />
})
const LiveTool = memo(function LiveTool({
  history,
  page,
  item,
  active,
  checkedItems
}: {
  history: SessionHistoryState
  page: HistoryPageState<HistoryItem>
  item: HistoryItem
  active: boolean
  checkedItems: WeakSet<HistoryItem>
}) {
  const source = useContext(SessionBackgroundTasks)?.source.backgroundTasks
  const row = useHistoryRow(page, item)
  const action = row.value.work?.action
  const possibleTask =
    item.kind === 'commandExecution' || (item.kind === 'tool' && (!action || action.kind === 'command'))
  const settled = row.value.completed || !active
  useEffect(() => {
    // The selected-session read already brings recent tasks. Look up older command and agent
    // headers when their tool run is opened, leaving unrelated and folded history alone.
    if (!source || !possibleTask || !settled || checkedItems.has(item)) return
    checkedItems.add(item)
    void source.ensureForItem(item.sessionId, item.id)
  }, [source, item, possibleTask, settled, checkedItems])
  return <Tool history={history} item={row.value} sequence={row.sequence} active={active} />
})

const sameTaskEnd = (left: BackgroundTask | undefined, right: BackgroundTask) =>
  left?.id === right.id &&
  (left.state.kind === 'ended'
    ? right.state.kind === 'ended' &&
      left.state.reason === right.state.reason &&
      left.state.exitCode === right.state.exitCode
    : right.state.kind !== 'ended')

/** The Turn's background tasks by the Item that started them. Renews only when one arrives or ends. */
function useBackgroundTaskItems(sessionId: string, turnId: string) {
  const source = useContext(SessionBackgroundTasks)?.source.backgroundTasks
  const read = useMemo(() => {
    let previous = new Map<string, BackgroundTask>()
    let previousTasks: ReturnType<NonNullable<typeof source>['readSession']>['tasks'] | undefined
    return () => {
      const tasks = source?.readSession(sessionId).tasks
      if (tasks === previousTasks) return previous
      previousTasks = tasks
      const next = new Map<string, BackgroundTask>()
      for (const task of tasks ?? []) {
        if (task.turnId === turnId && task.itemId && task.kind !== 'agent') next.set(task.itemId, task)
      }
      if (next.size !== previous.size || [...next].some(([item, task]) => !sameTaskEnd(previous.get(item), task)))
        previous = next
      return previous
    }
  }, [source, sessionId, turnId])
  return useSyncExternalStore(source?.subscribe ?? subscribeToNothing, read)
}

/**
 * A live task remains visible below the Turn line when the work folds. A provider task that
 * carries a subagent (`subagents`) is that child's line, never a background task (GEN-308).
 */
export function KeptBackgroundTasks({
  sessionId,
  turnId,
  subagents
}: {
  sessionId: string
  turnId: string
  subagents: ReadonlySet<string>
}) {
  const items = useBackgroundTaskItems(sessionId, turnId)
  return [...items]
    .filter(([item, task]) => task.state.kind !== 'ended' && !subagents.has(item))
    .map(([item, task]) => (
      <HistoryEntry key={item} id={item}>
        <SessionBackgroundTaskRow sessionId={sessionId} taskId={task.id} />
      </HistoryEntry>
    ))
}

function BackgroundWorkItem({
  history,
  page,
  item,
  taskId
}: {
  history: SessionHistoryState
  page: HistoryPageState<HistoryItem>
  item: HistoryItem
  taskId: string
}) {
  const { value, sequence } = useHistoryRow(page, item)
  const work = value.work!
  const command = useHistoryText(
    history,
    work.title,
    sequence,
    item.kind === 'commandExecution' || work.action?.kind === 'command'
  )
  return (
    <HistoryEntry id={item.id}>
      <SessionBackgroundTaskRow sessionId={item.sessionId} taskId={taskId} command={command.text} />
    </HistoryEntry>
  )
}

/**
 * Where an open Turn is split by its agent's latest wait for its subagents: the work from
 * `position` on came after it, and `open` shows the work before it too, above `line`.
 */
export type WorkSplit = { position: number; open: boolean; line: React.ReactNode }

/** The first subagent of each group the work showed, so folding keeps the groups as they were. */
export type LaunchGroups = Set<string>

export function HistoryWork({
  history,
  turn,
  active,
  split,
  launchGroups
}: {
  history: SessionHistoryState
  turn: TurnOverview
  active: boolean
  split?: WorkSplit
  launchGroups?: LaunchGroups
}) {
  const questions = useQuestionReceipts(history, turn)
  const unsettled = turn.status === 'working' || turn.status === 'stopping'
  const page = useHistoryChild(
    history,
    `items:${turn.id}`,
    () => history.items(turn.id, 'all'),
    (expected) => history.releaseItems(turn.id, 'all', expected)
  )
  return (
    <HistoryCollection
      page={page}
      first={unsettled ? 'latest' : 'first'}
      from={split && !split.open ? split.position : undefined}
    >
      {(rows) => (
        <WorkRows
          history={history}
          questions={questions}
          split={split}
          launchGroups={launchGroups}
          owner={{ turnId: turn.id, finalId: turn.finalAssistantMessage?.id }}
          page={page}
          rows={rows}
          active={active}
        />
      )}
    </HistoryCollection>
  )
}

/**
 * One subagent's own work in the Subagents tab (GEN-308), read page by page by the child, as a
 * Turn's work is: its tool runs, messages and the children it launched, each a line of its own.
 */
export function HistorySubagentActivity({ history, child }: { history: SessionHistoryState; child: HistoryItem }) {
  const active = childRunning(child)
  const page = useHistoryChild(
    history,
    `subagent-activity:${child.id}`,
    () => history.subagentActivity(child.id),
    (expected) => history.releaseSubagentActivity(child.id, expected)
  )
  return (
    <HistoryCollection page={page} first={active ? 'latest' : 'first'}>
      {(rows) => (
        <WorkRows
          history={history}
          owner={{ turnId: child.turnId, childItemId: child.id }}
          page={page}
          rows={rows}
          active={active}
        />
      )}
    </HistoryCollection>
  )
}

/** Whose work the rows are: a Turn's, or one subagent's within that Turn. */
type WorkOwner = { turnId: string; finalId?: string; childItemId?: string }

/** Overlapping resident groups retain their identity when their first page leaves. */
function WorkRows({
  history,
  owner,
  questions,
  page,
  rows: resident,
  active,
  split,
  launchGroups
}: {
  history: SessionHistoryState
  questions?: ReturnType<typeof useQuestionReceipts>
  owner: WorkOwner
  page: HistoryPageState<HistoryItem>
  rows: HistoryItem[]
  active: boolean
  split?: WorkSplit
  launchGroups?: LaunchGroups
}) {
  // The work before the wait is folded, and the page that holds the rest also holds its end.
  const from = split && !split.open ? split.position : undefined
  const rows = from === undefined ? resident : resident.filter((item) => item.position >= from)
  const checkedItems = useRef(new WeakSet<HistoryItem>())
  const taskItems = useBackgroundTaskItems(history.scope.sessionId, owner.turnId)
  const runningTask = (item: HistoryItem) => {
    const task = taskItems.get(item.id)
    return !!task && task.state.kind !== 'ended'
  }
  const detail = useTimelineDetail()
  // A background command stands on its own while it runs, then joins the calls around it.
  const partOfRun = (item: HistoryItem) => item.kind === 'reasoning' || (groupedTool(item) && !runningTask(item))
  const previous = useRef<Array<{ key: string; first: number; last: number }>>([])
  const gaps = new Set(
    historyGaps(page)
      .filter(({ earlier, later }) => {
        const left = page.entry(earlier.ids.at(-1)!)!.position
        const right = page.entry(later.ids[0]!)!.position
        // A run can lose its middle pages after we observed them together.
        return !previous.current.some(({ first, last }) => first <= left && last >= right)
      })
      .map(({ later }) => later.ids[0])
  )
  const groups: HistoryItem[][] = []
  const childTasks = new Set<string>()
  for (const item of rows) {
    const child = item.subagent
    if (
      item.childItemId === owner.childItemId &&
      item.kind === 'subagent' &&
      child?.origin === 'delegated' &&
      child.taskId
    )
      childTasks.add(child.taskId)
  }
  let adjacentWork = false
  let adjacentChildren = false
  // Place receipts between groups, even when the preceding Item itself is hidden.
  const insertions = new Map<number, React.ReactNode[]>()
  function insertQuestions(anchor: string | null) {
    const receipts = questions?.get(anchor)
    if (!receipts) return
    adjacentWork = adjacentChildren = false
    const index = groups.length
    insertions.set(index, [...(insertions.get(index) ?? []), ...receipts])
  }
  // Older histories have no anchor. Preserve their Request order at the start of work.
  if (from === undefined) insertQuestions(null)
  let splitAt: number | undefined
  const insertSplit = () => {
    adjacentWork = adjacentChildren = false
    splitAt = groups.length
    insertions.set(splitAt, [...(insertions.get(splitAt) ?? []), split!.line])
  }
  // Receipts of Items out of view belong to the work above, which is folded while only its rest shows.
  if (questions?.size && from === undefined) {
    const mounted = new Set(rows.map((item) => item.id))
    for (const id of questions.keys()) if (id !== null && !mounted.has(id)) insertQuestions(id)
  }
  for (const [index, item] of rows.entries()) {
    if (index) insertQuestions(rows[index - 1]!.id)
    if (split && splitAt === undefined && item.position >= split.position) insertSplit()
    // A subagent's own work is read by the child, in the Subagents tab (GEN-308); a child never
    // lists itself, so a malformed self-reference cannot loop.
    if (item.childItemId !== owner.childItemId || item.id === owner.childItemId) continue
    if (gaps.has(item.id)) adjacentWork = adjacentChildren = false
    if (
      item.kind === 'reasoning' &&
      (detail.reasoning === 'hidden' || (item.completed && item.text.complete && !item.text.preview.trim()))
    )
      continue
    // The child's line stands for the `delegate` call that started it, so children delegated one
    // after another still share one header.
    const delegated = delegatedTaskOf(item)
    if (delegated && childTasks.has(delegated)) continue
    if (subagentWaitCall(item)) continue
    // Children launched together share one header, as a tool run's calls do. A follow-up task to
    // the same child is a launch of its own, so the earlier task keeps its line.
    if (item.kind === 'subagent') {
      if (adjacentChildren) groups.at(-1)!.push(item)
      else groups.push([item])
      adjacentChildren = true
      adjacentWork = false
      continue
    }
    adjacentChildren = false
    // A Turn's notices and plans have their own place; a child's are part of its work.
    if (
      item.kind === 'userMessage' ||
      (!owner.childItemId &&
        ((item.kind === 'notice' && !inlineCompaction(item) && !isSteerItem(item) && !pushedResult(item)) ||
          item.kind === 'plan')) ||
      (owner.finalId !== undefined && item.id === owner.finalId)
    ) {
      adjacentWork = false
      continue
    }
    const inRun = partOfRun(item)
    if (inRun && adjacentWork) groups.at(-1)!.push(item)
    else groups.push([item])
    adjacentWork = inRun
  }
  if (rows.length) insertQuestions(rows.at(-1)!.id)
  if (split && splitAt === undefined) insertSplit()
  const claimed = new Set<string>()
  const identified = groups.map((items) => {
    const first = items[0]!,
      last = items.at(-1)!
    const tools = items.every(partOfRun) && (items.length > 1 || first.kind !== 'reasoning')
    const prior = tools
      ? previous.current.find(
          (range) => !claimed.has(range.key) && range.first <= last.position && range.last >= first.position
        )
      : undefined
    let key = prior?.key ?? first.id
    while (claimed.has(key)) key = `run:${key}`
    claimed.add(key)
    return { items, tools, key, first: first.position, last: last.position }
  })
  useLayoutEffect(() => {
    previous.current = identified.filter((group) => group.tools).map(({ key, first, last }) => ({ key, first, last }))
    if (!launchGroups) return
    for (const { items } of identified)
      if (items[0]!.kind === 'subagent')
        for (const [index, item] of items.entries())
          if (index) launchGroups.delete(item.id)
          else launchGroups.add(item.id)
  })
  const rendered = identified.map((group) => {
    const first = group.items[0]!
    // The group displays every child it holds, so retention keeps the rows between them too.
    if (first.kind === 'subagent')
      return (
        <HistoryEntry
          key={group.key}
          id={first.id}
          through={group.items.length > 1 ? group.items.at(-1)!.id : undefined}
        >
          <SubagentLines items={group.items} />
        </HistoryEntry>
      )
    if (first.kind === 'assistantMessage')
      return <LiveReply key={group.key} history={history} page={page} item={first} active={active} />
    const task = taskItems.get(first.id)
    if (task && first.work && !group.tools)
      return !active && runningTask(first) ? null : (
        <BackgroundWorkItem key={group.key} history={history} page={page} item={first} taskId={task.id} />
      )
    if (!group.tools)
      return (
        <HistoryEntry key={group.key} id={first.id}>
          {pushedResult(first) ? (
            <DelegatedEndLines
              taskIds={first.delegatedTaskIds!}
              fallback={<LiveItem history={history} page={page} item={first} active={active} />}
            />
          ) : (
            <LiveItem history={history} page={page} item={first} active={active} />
          )}
        </HistoryEntry>
      )
    const header = (item: HistoryItem) => {
      const ended = taskItems.get(item.id)
      return ended ? endedTaskHeader(item, active, ended) : callHeader(item, active)
    }
    const calls = group.items.filter(groupedTool).map(header)
    const hasThoughts = calls.length < group.items.length
    const live = calls.some((call) => call.status === 'running')
    const last = group.items.at(-1)!
    const thinking = active && last.kind === 'reasoning' && !last.completed
    const renderItem = (item: HistoryItem, expanded: boolean) => {
      if (item.kind === 'reasoning')
        return expanded ? (
          <HistoryEntry key={item.id} id={item.id}>
            <LiveItem history={history} page={page} item={item} active={active} />
          </HistoryEntry>
        ) : null
      const ended = taskItems.get(item.id)
      return (
        <div
          key={item.id}
          data-history-entry={expanded && !ended ? item.id : undefined}
          data-item-id={item.id}
          data-work-status={header(item).status}
        >
          {expanded && ended && <BackgroundWorkItem history={history} page={page} item={item} taskId={ended.id} />}
          {expanded && !ended && (
            <LiveTool history={history} page={page} item={item} active={active} checkedItems={checkedItems.current} />
          )}
        </div>
      )
    }
    return (
      <ToolRun
        key={group.key}
        historyEntryId={first.id}
        defaultExpanded={
          (calls.length > 0 && detail.toolCalls === 'open') || (hasThoughts && detail.reasoning === 'open')
        }
        run={{ calls, summary: toolRunSummary(calls, live), live }}
        thinking={thinking}
        renderCalls={(expanded) => group.items.map((item) => renderItem(item, expanded))}
      />
    )
  })
  if (!insertions.size) return rendered
  const work: React.ReactNode[] = []
  for (const [index, row] of rendered.entries()) work.push(...(insertions.get(index) ?? []), row)
  work.push(...(insertions.get(rendered.length) ?? []))
  return work
}

export function HistoryOpeningNotice({
  history,
  item,
  sequence
}: {
  history: SessionHistoryState
  item: HistoryItem
  sequence: number
}) {
  return (
    <HistoryEntry id={item.id}>
      <HistoryMessage history={history} item={item} sequence={sequence} active={false} />
    </HistoryEntry>
  )
}

/**
 * The subagents a Turn launched, in place of its folded work: the lines its work shows, in the same
 * groups, each with its live state. The Turn reads them apart from its work, so a fold needs none
 * of it, and ahead of the fold, so no line is ever missing between the two.
 */
export function HistoryLaunches({
  history,
  turn,
  shown,
  before = Infinity,
  groups
}: {
  history: SessionHistoryState
  turn: TurnOverview
  shown: boolean
  /** Later launches stand with the work since the agent's wait. */
  before?: number
  groups: LaunchGroups
}) {
  const { launches, error, retry } = useTurnLaunches(history, turn.id, !!turn.launchCount)
  if (!shown) return null
  if (!turn.launchCount) return <KeptSubagents turnId={turn.id} />
  const shownGroups: HistoryItem[][] = []
  for (const item of launches) {
    if (item.position >= before) continue
    if (!shownGroups.length || groups.has(item.id)) shownGroups.push([item])
    else shownGroups.at(-1)!.push(item)
  }
  return (
    <HistoryContent view={{ pending: false, error }} onRetry={retry}>
      {shownGroups.length ? (
        <div data-slot="turn-launches" className="flex flex-col gap-1">
          {shownGroups.map((items) => (
            <HistoryEntry
              key={items[0]!.id}
              id={items[0]!.id}
              through={items.length > 1 ? items.at(-1)!.id : undefined}
            >
              <SubagentLines items={items} />
            </HistoryEntry>
          ))}
        </div>
      ) : null}
    </HistoryContent>
  )
}

/** What the agent last said before it waited, in sight above its subagents until the Turn ends. */
export function HistoryWaitMessage({
  history,
  turn,
  before
}: {
  history: SessionHistoryState
  turn: TurnOverview
  before: number
}) {
  const page = useHistoryChild(
    history,
    `items:${turn.id}`,
    () => history.items(turn.id, 'all'),
    (expected) => history.releaseItems(turn.id, 'all', expected)
  )
  useSyncExternalStore(page.subscribe, page.version)
  const found = page
    .entries()
    .findLast((item) => item.kind === 'assistantMessage' && !item.childItemId && item.position < before)
  // Its page can leave while the work since the wait grows. The words stay.
  const last = useRef(found)
  useLayoutEffect(() => {
    if (found) last.current = found
  })
  const message = found ?? last.current
  return message ? <LiveReply history={history} page={page} item={message} active={false} /> : null
}

export function useTurnNotices(history: SessionHistoryState, turn: TurnOverview) {
  return useHistoryChild(
    history,
    `notices:${turn.id}`,
    () => history.items(turn.id, 'notices'),
    (expected) => history.releaseItems(turn.id, 'notices', expected)
  )
}

// Older Claude histories stored the SDK's rate-limit text as a separate notice.
export function limitEcho(turn: TurnOverview, item: HistoryItem) {
  return (
    !!turn.limit &&
    turn.modelProvider.preview === 'Claude' &&
    item.text.complete &&
    /^(?:You've hit your .*limit\b|API Error: 429\b)/i.test(item.text.preview)
  )
}

export function HistoryNotices({ history, turn }: { history: SessionHistoryState; turn: TurnOverview }) {
  const page = useTurnNotices(history, turn)
  if (turn.noticeCount <= (turn.openingNotice ? 1 : 0)) return null
  return (
    <HistoryCollection page={page}>
      {(rows) =>
        rows
          .filter(
            (item) =>
              item.id !== turn.openingNotice?.id &&
              !limitEcho(turn, item) &&
              item.text.preview !== 'Steering continued in the next turn.' &&
              !inlineCompaction(item) &&
              !isSteerItem(item) &&
              !pushedResult(item) &&
              !pushedRequest(item)
          )
          .map((item) => (
            <HistoryEntry key={item.id} id={item.id}>
              <LiveMessage history={history} page={page} item={item} />
            </HistoryEntry>
          ))
      }
    </HistoryCollection>
  )
}

export function HistoryPlans({ history, turn }: { history: SessionHistoryState; turn: TurnOverview }) {
  const page = useHistoryChild(
    history,
    `plans:${turn.id}`,
    () => history.items(turn.id, 'plans'),
    (expected) => history.releaseItems(turn.id, 'plans', expected)
  )
  if (!turn.planCount) return null
  return (
    <HistoryCollection page={page}>
      {(rows) =>
        rows.map((item) => (
          <HistoryEntry key={item.id} id={item.id}>
            <LiveMessage history={history} page={page} item={item} />
          </HistoryEntry>
        ))
      }
    </HistoryCollection>
  )
}
