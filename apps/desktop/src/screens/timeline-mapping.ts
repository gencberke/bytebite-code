import type { FileChange, Item, Turn } from '@/generated/contracts'
import type {
  AssistantMessageView,
  DeferredFileChangeView,
  DiffHunkView,
  DiffLineView,
  TurnBarView,
  UserMessageView
} from '@/components/session-timeline/timeline-view'
import { turnDurationLabel } from '@/components/session-timeline/turn-wording'

export const messageTime = (timestamp: number) =>
  new Date(timestamp).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })

export function userMessage(item: Item): UserMessageView {
  return { text: item.text, timeLabel: messageTime(item.createdAtMs), delivery: 'sent' }
}

export function assistantMessage(item: Item): AssistantMessageView {
  return { text: item.text, timeLabel: messageTime(item.createdAtMs) }
}

/** A summary scans line boundaries without allocating line slices or row objects. */
function scanProviderDiff(diff: string, bodyKind: 'added' | 'removed' | undefined, hunks?: DiffHunkView[]) {
  let additions = 0
  let deletions = 0
  let hasPatch = false
  let hunk: DiffHunkView | undefined
  let oldNumber = 1
  let newNumber = 1
  let oldRemaining = 0
  let newRemaining = 0
  const headerPattern = /@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/y
  const row = (kind: DiffLineView['kind'], start: number, end: number, oldNumber?: number, newNumber?: number) => {
    hasPatch = true
    if (kind === 'added') additions++
    if (kind === 'removed') deletions++
    if (hunks) (hunk ??= []).push({ kind, text: diff.slice(start, end), oldNumber, newNumber })
  }
  for (let start = 0; start < diff.length;) {
    const newline = diff.indexOf('\n', start)
    const end = newline === -1 ? diff.length : newline
    if (bodyKind) {
      row(
        bodyKind,
        start,
        end,
        bodyKind === 'removed' ? oldNumber++ : undefined,
        bodyKind === 'added' ? newNumber++ : undefined
      )
      start = end + 1
      continue
    }
    const prefix = diff[start]
    headerPattern.lastIndex = start
    const header = prefix === '@' ? headerPattern.exec(diff) : null
    if (header) {
      if (hunk) hunks?.push(hunk)
      hunk = undefined
      oldNumber = Number(header[1])
      newNumber = Number(header[3])
      oldRemaining = Number(header[2] ?? 1)
      newRemaining = Number(header[4] ?? 1)
      // Within declared hunk ranges even "+++ " and "--- " consume a source line.
    } else if (prefix === '+' && newRemaining > 0) {
      row('added', start + 1, end, undefined, newNumber++)
      newRemaining--
    } else if (prefix === '-' && oldRemaining > 0) {
      row('removed', start + 1, end, oldNumber++)
      oldRemaining--
    } else if (prefix === ' ' && oldRemaining > 0 && newRemaining > 0) {
      row('context', start + 1, end, oldNumber++, newNumber++)
      oldRemaining--
      newRemaining--
    }
    start = end + 1
  }
  if (hunk) hunks?.push(hunk)
  return { additions, deletions, hasPatch }
}

export function providerFileChange({ path, change, diff }: FileChange): DeferredFileChangeView {
  // Codex add/delete payloads contain the file body; updates contain a patch.
  const bodyKind = change === 'add' ? 'added' : change === 'delete' ? 'removed' : undefined
  const summary = scanProviderDiff(diff, bodyKind)
  return {
    path,
    change: bodyKind === 'added' ? 'added' : bodyKind === 'removed' ? 'deleted' : 'modified',
    ...summary,
    diffUnavailable: change === 'update' && diff.length > 0 && !summary.hasPatch,
    readHunks() {
      const hunks: DiffHunkView[] = []
      scanProviderDiff(diff, bodyKind, hunks)
      return hunks
    }
  }
}

export function turnBar(turn: Turn, now: number, modelLabel: (model: string) => string): TurnBarView {
  const seconds = Math.max(0, Math.floor(((turn.settledAtMs ?? now) - turn.startedAtMs) / 1000))
  return {
    status: turn.status,
    durationLabel: turnDurationLabel(seconds),
    model: modelLabel(turn.modelSelection.model)
  }
}
