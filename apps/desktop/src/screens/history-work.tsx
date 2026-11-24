import { memo, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from 'react'
import type { HistoryPageState } from '@/app/history-page-state'
import { historyGaps } from '@/app/history-window'
import { useHistoryChild } from './use-history-child'
import { HistoryEntry } from '@/components/session-timeline/history-content'
import { WorkReplySlot } from '@/components/session-timeline/reply-placement'
import type { HistoryItem, HistoryFileChange, TurnOverview } from '@/generated/contracts'
import type { SessionHistoryState } from '@/app/session-history-state'
import type { DeferredFileChangeView, ToolCallView } from '@/components/session-timeline/timeline-view'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { ToolLine, ToolDetailContent } from '@/components/session-timeline/tool-line'
import { toolCallTarget, toolCallVerb, toolRunSummary } from '@/components/session-timeline/tool-call-wording'
import { FileChangeCard } from '@/components/session-timeline/file-change-card'
import { useHistoryText } from '@/app/use-history-text'
import { HistoryContent } from '@/components/session-timeline/history-content'
import { HistoryMessage, HistoryReply } from './history-messages'
import { HistoryCollection, useHistoryRow } from './history-collection'
import { providerFileChange } from './timeline-mapping'
import { isSteerItem } from './steer-mapping'

const hasToolInput = (kind: HistoryItem['kind']) => kind === 'mcpToolCall' || kind === 'webSearch'
const groupedTool = (item: HistoryItem) =>
  !!item.work && (item.kind === 'tool' || item.kind === 'commandExecution' || hasToolInput(item.kind))

function callHeader(item: HistoryItem, active: boolean, title = item.work?.title.preview ?? ''): ToolCallView {
  const status = item.work?.status
  const outcome = !status || status === 'unconfirmed' || (!active && status === 'running') ? 'unknown' : status
  const action = item.work?.action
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
    target: toolCallTarget(action, title, item.kind === 'fileChange' ? item.work?.changeCount : undefined),
    intent: action?.intent
  }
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
  const title = useHistoryText(history, work.title, sequence, !fileChange)
  const header = callHeader(item, active, title.text)
  // A shell command's full text is its title, whichever provider ran it.
  const command = item.kind === 'commandExecution' || work.action?.kind === 'command' ? title.text : undefined
  return (
    <HistoryContent view={title} onRetry={title.retry}>
      {fileChange || title.text !== undefined ? (
        <ToolLine
          call={{ ...header, command }}
          hasContent={
            !!command ||
            (hasToolInput(item.kind) && item.text.byteLength !== '0') ||
            work.output.byteLength !== '0' ||
            work.changeCount > 0
          }
          renderDetails={() => (
            <>
              <Output
                history={history}
                item={item}
                sequence={sequence}
                command={command}
                failed={header.status === 'failed'}
              />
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
  command,
  failed
}: {
  history: SessionHistoryState
  item: HistoryItem
  sequence: number
  command?: string
  failed: boolean
}) {
  const work = item.work!
  const output = useHistoryText(history, work.output, sequence, true, item.completed, true)
  const input = useHistoryText(history, item.text, sequence, hasToolInput(item.kind), item.completed, true)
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
      {output.text !== undefined || input.text !== undefined ? (
        <ToolDetailContent
          command={command}
          input={input.text}
          output={output.text}
          failed={failed}
          outputDroppedBytes={current ? droppedBytes : accepted.current}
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
  active
}: {
  history: SessionHistoryState
  page: HistoryPageState<HistoryItem>
  item: HistoryItem
  active: boolean
}) {
  const row = useHistoryRow(page, item)
  return <Tool history={history} item={row.value} sequence={row.sequence} active={active} />
})

export function HistoryWork({
  history,
  turn,
  active
}: {
  history: SessionHistoryState
  turn: TurnOverview
  active: boolean
}) {
  const unsettled = turn.status === 'working' || turn.status === 'stopping'
  const page = useHistoryChild(
    history,
    `items:${turn.id}`,
    () => history.items(turn.id, 'all'),
    (expected) => history.releaseItems(turn.id, 'all', expected)
  )
  return (
    <HistoryCollection page={page} first={unsettled ? 'latest' : 'first'}>
      {(rows) => <WorkRows history={history} turn={turn} page={page} rows={rows} active={active} />}
    </HistoryCollection>
  )
}

/** Overlapping resident groups retain their identity when their first page leaves. */
function WorkRows({
  history,
  turn,
  page,
  rows,
  active
}: {
  history: SessionHistoryState
  turn: TurnOverview
  page: HistoryPageState<HistoryItem>
  rows: HistoryItem[]
  active: boolean
}) {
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
  let adjacentTools = false
  for (const item of rows) {
    if (gaps.has(item.id)) adjacentTools = false
    if (
      item.kind === 'userMessage' ||
      (item.kind === 'notice' && !isSteerItem(item)) ||
      item.kind === 'plan' ||
      item.id === turn.finalAssistantMessage?.id
    ) {
      adjacentTools = false
      continue
    }
    const tool = groupedTool(item)
    if (tool && adjacentTools) groups.at(-1)!.push(item)
    else groups.push([item])
    adjacentTools = tool
  }
  const claimed = new Set<string>()
  const identified = groups.map((items) => {
    const first = items[0]!,
      last = items.at(-1)!
    const tools = items.every(groupedTool)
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
  })
  return identified.map((group) => {
    const first = group.items[0]!
    if (first.kind === 'assistantMessage')
      return <LiveReply key={group.key} history={history} page={page} item={first} active={active} />
    if (!group.tools)
      return (
        <HistoryEntry key={group.key} id={first.id}>
          <LiveItem history={history} page={page} item={first} active={active} />
        </HistoryEntry>
      )
    const calls = group.items.map((item) => callHeader(item, active))
    const live = calls.some((call) => call.status === 'running')
    return (
      <ToolRun
        key={group.key}
        historyEntryId={first.id}
        run={{ calls, summary: toolRunSummary(calls, live), live }}
        renderCalls={(expanded) =>
          group.items.map((item) => (
            <div
              key={item.id}
              data-history-entry={expanded ? item.id : undefined}
              data-item-id={item.id}
              data-work-status={callHeader(item, active).status}
            >
              {expanded ? <LiveTool history={history} page={page} item={item} active={active} /> : null}
            </div>
          ))
        }
      />
    )
  })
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

export function HistoryNotices({ history, turn }: { history: SessionHistoryState; turn: TurnOverview }) {
  const page = useHistoryChild(
    history,
    `notices:${turn.id}`,
    () => history.items(turn.id, 'notices'),
    (expected) => history.releaseItems(turn.id, 'notices', expected)
  )
  if (turn.noticeCount <= (turn.openingNotice ? 1 : 0)) return null
  return (
    <HistoryCollection page={page}>
      {(rows) =>
        rows
          .filter((item) => item.id !== turn.openingNotice?.id && !isSteerItem(item))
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
