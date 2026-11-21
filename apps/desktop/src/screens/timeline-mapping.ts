import type { FileChange, Item, Turn } from '@/generated/contracts'
import type {
  AssistantMessageView,
  DiffLineView,
  FileChangeView,
  TurnBarView,
  UserMessageView
} from '@/components/session-timeline/timeline-view'
import { turnDurationLabel } from '@/components/session-timeline/turn-wording'

const time = (timestamp: number) => new Date(timestamp).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' })

export function userMessage(item: Item): UserMessageView {
  return { text: item.text, timeLabel: time(item.createdAtMs), delivery: 'sent' }
}

export function assistantMessage(item: Item): AssistantMessageView {
  return { text: item.text, timeLabel: time(item.createdAtMs) }
}

export function providerFileChange(change: FileChange): FileChangeView {
  const lines = change.diff ? change.diff.replace(/\n$/, '').split('\n') : []
  // Codex add/delete payloads contain the file body; updates contain a patch.
  const bodyKind = change.change === 'add' ? 'added' : change.change === 'delete' ? 'removed' : undefined
  let additions = bodyKind === 'added' ? lines.length : 0
  let deletions = bodyKind === 'removed' ? lines.length : 0
  const hunks: DiffLineView[][] = []
  let hunk: DiffLineView[] = []
  let oldNumber = 1
  let newNumber = 1
  let oldRemaining = 0
  let newRemaining = 0
  for (const text of lines) {
    if (bodyKind) {
      hunk.push({
        kind: bodyKind,
        text,
        oldNumber: bodyKind === 'removed' ? oldNumber++ : undefined,
        newNumber: bodyKind === 'added' ? newNumber++ : undefined
      })
      continue
    }
    const header = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/.exec(text)
    if (header) {
      if (hunk.length) hunks.push(hunk)
      hunk = []
      oldNumber = Number(header[1])
      newNumber = Number(header[3])
      oldRemaining = Number(header[2] ?? 1)
      newRemaining = Number(header[4] ?? 1)
      // File headers are outside a hunk. Within its declared ranges, even
      // "+++ " and "--- " are source content and consume a line.
    } else if (text.startsWith('+') && newRemaining > 0) {
      hunk.push({ kind: 'added', text: text.slice(1), newNumber: newNumber++ })
      additions++
      newRemaining--
    } else if (text.startsWith('-') && oldRemaining > 0) {
      hunk.push({ kind: 'removed', text: text.slice(1), oldNumber: oldNumber++ })
      deletions++
      oldRemaining--
    } else if (text.startsWith(' ') && oldRemaining > 0 && newRemaining > 0) {
      hunk.push({ kind: 'context', text: text.slice(1), oldNumber: oldNumber++, newNumber: newNumber++ })
      oldRemaining--
      newRemaining--
    }
  }
  if (hunk.length) hunks.push(hunk)
  return {
    path: change.path,
    change: change.change === 'add' ? 'added' : change.change === 'delete' ? 'deleted' : 'modified',
    additions,
    deletions,
    hunks,
    diffUnavailable: change.change === 'update' && lines.length > 0 && hunks.length === 0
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
