import { memo, useCallback, useMemo, useSyncExternalStore } from 'react'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { ToolLine } from '@/components/session-timeline/tool-line'
import { toolRunSummary } from '@/components/session-timeline/tool-call-wording'
import type { Item } from '@/generated/contracts'
import { SessionItem } from './session-item'
import type { SessionDetailState } from './session-detail-state'
import { toolCall, workStatus } from './timeline-item'

type WorkGroup = { kind: 'item'; id: string } | { kind: 'tools'; ids: string[] }

/** Partition on structural changes only; streaming content stays in the Item subscriptions. */
export function partitionTurnItems(items: Item[], active: boolean) {
  // While the Turn works, every reply is part of its work, in order; once it settles, the
  // last completed reply becomes the answer that stays visible under the fold. A reply cut
  // off by a failure or Stop stays folded with the work, under its "not saved" notice.
  const answer = active ? undefined : items.findLast((item) => item.kind === 'assistantMessage' && item.completed)?.id
  const kept = items.filter((item) => item.kind === 'notice').map((item) => item.id)
  const work: WorkGroup[] = []
  let adjacentTools = false
  for (const item of items) {
    if (item.kind === 'userMessage' || item.kind === 'notice' || item.id === answer) {
      adjacentTools = false
      continue
    }
    if (item.kind === 'tool' || item.kind === 'commandExecution') {
      const last = work.at(-1)
      if (adjacentTools && last?.kind === 'tools') last.ids.push(item.id)
      else work.push({ kind: 'tools', ids: [item.id] })
      adjacentTools = true
    } else {
      work.push({ kind: 'item', id: item.id })
      adjacentTools = false
    }
  }
  return { answer, kept, work }
}

const GroupedTool = memo(function GroupedTool({
  id,
  source,
  active,
  expanded
}: {
  id: string
  source: SessionDetailState
  active: boolean
  expanded: boolean
}) {
  const item = useSyncExternalStore(
    useCallback((listener) => source.subscribe(id, listener), [id, source]),
    useCallback(() => source.item(id), [id, source])
  )
  if (!item?.work) return null
  return (
    <>
      <span data-item-id={id}>
        <span data-work-status={workStatus(item, active)} />
      </span>
      {expanded && <ToolLine call={toolCall(item, active)} />}
    </>
  )
})

const ToolGroup = memo(function ToolGroup({
  ids,
  source,
  active
}: {
  ids: string[]
  source: SessionDetailState
  active: boolean
}) {
  const store = useMemo(() => {
    // Output fragments replace the Item and work object, but retain these header fields.
    const headerItem = (id: string) => {
      const item = source.item(id)
      return (
        item && {
          kind: item.kind,
          work: item.work && {
            title: item.work.title,
            status: item.work.status,
            changes: item.work.changes
          }
        }
      )
    }
    const headers = ids.map(headerItem)
    let rows = ids.map((id) => source.item(id))
    const update = (id: string, index: number) => {
      const next = headerItem(id)
      const previous = headers[index]
      if (
        next?.kind === previous?.kind &&
        next?.work?.title === previous?.work?.title &&
        next?.work?.status === previous?.work?.status &&
        next?.work?.changes === previous?.work?.changes &&
        Boolean(next?.work) === Boolean(previous?.work) &&
        Boolean(next) === Boolean(previous)
      )
        return false
      headers[index] = next
      rows = ids.map((id) => source.item(id))
      return true
    }
    return {
      subscribe: (listener: () => void) => {
        const unsubscribers = ids.map((id, index) =>
          source.subscribe(id, () => {
            if (update(id, index)) listener()
          })
        )
        let changed = false
        ids.forEach((id, index) => {
          if (update(id, index)) changed = true
        })
        if (changed) listener()
        return () => unsubscribers.forEach((unsubscribe) => unsubscribe())
      },
      snapshot: () => rows
    }
  }, [ids, source])
  const rows = useSyncExternalStore(store.subscribe, store.snapshot)
  const items = rows.filter((item): item is Item => !!item?.work)
  if (rows.some((item) => item && !item.work)) {
    return ids.map((id) => <SessionItem key={id} id={id} source={source} active={active} />)
  }
  if (!items.length) return null
  const calls = items.map((item) => toolCall({ ...item, work: { ...item.work!, output: ' ' } }, active))
  const live = calls.some((call) => call.status === 'running')
  return (
    <ToolRun
      run={{ summary: toolRunSummary(calls, live), calls, live }}
      renderCalls={(expanded) =>
        ids.map((id) => <GroupedTool key={id} id={id} source={source} active={active} expanded={expanded} />)
      }
    />
  )
})

export function SessionTurnWork({
  groups,
  source,
  active
}: {
  groups: WorkGroup[]
  source: SessionDetailState
  active: boolean
}) {
  return groups.map((group) =>
    group.kind === 'tools' ? (
      <ToolGroup key={group.ids[0]} ids={group.ids} source={source} active={active} />
    ) : (
      <SessionItem key={group.id} id={group.id} source={source} active={active} />
    )
  )
}
