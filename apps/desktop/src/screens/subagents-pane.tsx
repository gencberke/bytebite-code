import { useMemo } from 'react'
import type { SessionHistoryState } from '@/app/session-history-state'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { SubagentsPanel, type SubagentListEntry } from '@/components/session-timeline/child-work-panel'
import { HistoryContent } from '@/components/session-timeline/history-content'
import { SubagentNavigation, childRunning, childWorkView } from './child-work-mapping'
import { HistorySubagentActivity } from './history-work'
import { providerDisplayName, providerMark } from './provider-mapping'
import { ChildElapsed, SessionChildTasks, useChildTasks } from './subagent-lines'
import { useSessionSubagents } from './use-session-subagents'

/**
 * The side panel's Subagents tab (GEN-308): the open Session's children as an `Active` /
 * `Done` list, or one child's detail with its own work read page by page. A subagent stops
 * through its parent's Stop, as in its provider's own app (owner, 2026-12-06).
 */
export function SubagentsPane({
  history,
  provider,
  waiting,
  selectedId,
  onSelect,
  onBack
}: {
  history: SessionHistoryState
  /** The Session's provider, as the engine names it ("Claude"). */
  provider: string
  /** What each child waits on: a pending approval or question. */
  waiting: ReadonlyMap<string, 'approval' | 'answer'>
  selectedId?: string
  onSelect(childItemId?: string): void
  onBack(): void
}) {
  const { entries, error, retry } = useSessionSubagents(history)
  const tasks = useChildTasks(history.scope.sessionId)
  const mark = useMemo(() => <ProviderMark provider={providerMark(provider)} />, [provider])
  // A child's own children are lines in its work that open in this tab too.
  const navigation = useMemo(
    () => ({ waiting, provider, providerMark: mark, open: onSelect, selectedChildId: selectedId }),
    [waiting, provider, mark, onSelect, selectedId]
  )
  const providerName = providerDisplayName(provider)
  const list: SubagentListEntry[] = entries.flatMap((item) => {
    const child = childWorkView(item, { waitingFor: waiting.get(item.id), task: tasks.get(item.id), providerName })
    if (!child) return []
    return [
      {
        child,
        providerMark: mark,
        elapsed: childRunning(item) ? <ChildElapsed startedAtMs={item.subagent!.startedAtMs} /> : undefined,
        // Only the open child reads its work.
        activity: item.id === selectedId ? <HistorySubagentActivity history={history} child={item} /> : undefined
      }
    ]
  })
  if (error && !list.length) return <HistoryContent view={{ pending: false, error }} onRetry={retry} />
  return (
    <SubagentNavigation.Provider value={navigation}>
      <SessionChildTasks.Provider value={tasks}>
        <SubagentsPanel entries={list} selectedId={selectedId} onSelect={onSelect} onBack={onBack} />
      </SessionChildTasks.Provider>
    </SubagentNavigation.Provider>
  )
}
