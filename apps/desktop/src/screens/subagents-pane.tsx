import { useMemo } from 'react'
import type { SessionHistoryState } from '@/app/session-history-state'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { SubagentsPanel, type SubagentListEntry } from '@/components/session-timeline/child-work-panel'
import { HistoryContent } from '@/components/session-timeline/history-content'
import type { ModelLabel } from './model-labels'
import { SubagentNavigation, childRunning, childWorkView, delegatedChild } from './child-work-mapping'
import { DelegatedChildActivity } from './delegated-child-activity'
import type { DelegatedChildHistories } from '@/app/delegated-child-histories'
import { HistorySubagentActivity } from './history-work'
import { providerDisplayName, providerMark } from './provider-mapping'
import { ChildElapsed, SessionChildTasks, childMark, useChildTasks } from './subagent-lines'
import { useSessionSubagents } from './use-session-subagents'

/** A delegated child's own provider's mark (GEN-69). */
function markOf(provider: string) {
  return <ProviderMark provider={providerMark(provider)} />
}

/**
 * The side panel's Subagents tab (GEN-308): the open Session's children in one list
 * with inline reports, or one child's detail with its own work read page by page. A subagent stops
 * through its parent's Stop, as in its provider's own app (owner, 2026-12-06).
 */
export function SubagentsPane({
  history,
  provider,
  modelLabel,
  waiting,
  selectedId: requestedId,
  onSelect,
  onBack,
  childHistories,
  onOpenSession
}: {
  history: SessionHistoryState
  /** The Session's provider, as the engine names it ("Claude"). */
  provider: string
  modelLabel?: ModelLabel
  /** What each child waits on: a pending approval or question. */
  waiting: ReadonlyMap<string, 'approval' | 'answer'>
  selectedId?: string
  onSelect(childItemId?: string): void
  onBack(): void
  /** Where a delegated child's own history is read (GEN-69). */
  childHistories?: DelegatedChildHistories
  /** Opens a delegated child's Session; absent for one that no longer exists (GEN-69). */
  onOpenSession?: (sessionId: string) => (() => void) | undefined
}) {
  const { entries, pending, error, retry } = useSessionSubagents(history, requestedId)
  const selectedId = requestedId ? (entries[0]?.id ?? requestedId) : undefined
  const tasks = useChildTasks(history.scope.sessionId)
  const mark = useMemo(() => <ProviderMark provider={providerMark(provider)} />, [provider])
  // A child's own children are lines in its work that open in this tab too.
  const navigation = useMemo(
    () => ({ waiting, provider, providerMark: mark, markOf, open: onSelect, selectedChildId: selectedId }),
    [waiting, provider, mark, onSelect, selectedId]
  )
  const providerName = providerDisplayName(provider)
  // A progress update replaces just one immutable Item. Keep the other list rows
  // (including their clock elements) stable. Detail actions are always read live.
  const rowCache = useMemo(
    () => new WeakMap<(typeof entries)[number], SubagentListEntry>(),
    [waiting, tasks, providerName, modelLabel, mark]
  )
  const list: SubagentListEntry[] = entries.flatMap((item) => {
    const cached = !selectedId && rowCache.get(item)
    if (cached) return [cached]
    const child = childWorkView(item, {
      waitingFor: waiting.get(item.id),
      task: tasks.get(item.id),
      providerName,
      modelLabel
    })
    if (!child) return []
    const delegated = delegatedChild(item)
    // Only the open child reads its work: a delegated child's from its own Session (GEN-69).
    const selected = item.id === selectedId
    const entry: SubagentListEntry = {
      child,
      providerMark: childMark(item, navigation),
      providerName: delegated ? providerDisplayName(delegated.provider) : providerName,
      elapsed: childRunning(item) ? <ChildElapsed startedAtMs={item.subagent!.startedAtMs} /> : undefined,
      sessionId: delegated?.sessionId,
      activity: selected && !delegated ? <HistorySubagentActivity history={history} child={item} /> : undefined,
      details:
        selected && delegated && childHistories ? (
          <DelegatedChildActivity
            child={child}
            histories={childHistories}
            sessionId={delegated.sessionId}
            provider={delegated.provider}
          />
        ) : undefined,
      onOpenSession: selectedId && delegated ? onOpenSession?.(delegated.sessionId) : undefined
    }
    if (!selectedId) rowCache.set(item, entry)
    return [entry]
  })
  const feedback = pending || error ? <HistoryContent view={{ pending, error }} onRetry={retry} /> : undefined
  return (
    <SubagentNavigation.Provider value={navigation}>
      <SessionChildTasks.Provider value={tasks}>
        <SubagentsPanel
          entries={list}
          selectedId={selectedId}
          onSelect={onSelect}
          onBack={onBack}
          feedback={feedback}
        />
      </SessionChildTasks.Provider>
    </SubagentNavigation.Provider>
  )
}
