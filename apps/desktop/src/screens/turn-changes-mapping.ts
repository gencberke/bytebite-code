import type { TurnChangesLineView } from '@/components/session-timeline/turn-changes-line'
import type { TurnChanges } from '@/generated/contracts'

export function turnChangesView(changes?: TurnChanges): TurnChangesLineView | undefined {
  if (changes?.status !== 'measured' || changes.fileCount === 0 || !changes.kind) return undefined
  const { fileCount, additions, deletions, kind, singlePath } = changes
  return { fileCount, additions, deletions, kind, singlePath }
}
