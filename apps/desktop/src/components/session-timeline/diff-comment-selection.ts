import type { FileDiffMetadata, SelectedLineRange, SelectionSide } from '@pierre/diffs'

export type DiffCommentSelection = {
  sectionIndex: number
  startLine: number
  endLine: number
  startSide: SelectionSide
  endSide: SelectionSide
  label: string
  diff: string
}

type Row = {
  hunk: number
  old?: number
  next?: number
  anchor?: number
  text: string | undefined
}

// Walk the same unified order Pierre renders. Partial patch array indexes
// address only present lines, even when source coordinates start much later.
function* unifiedRows(file: FileDiffMetadata): Generator<Row> {
  for (const [hunk, block] of file.hunks.entries()) {
    let old = block.deletionStart
    let next = block.additionStart
    for (const part of block.hunkContent) {
      if (part.type === 'context') {
        for (let i = 0; i < part.lines; i++) {
          yield { hunk, old: old++, next: next++, text: file.additionLines[part.additionLineIndex + i] }
        }
      } else {
        // The empty side of a one-sided excerpt names the line before
        // this edit. Zero-count hunks already store that coordinate.
        const oldAnchor = old - (block.deletionCount ? 1 : 0)
        const newAnchor = next - (block.additionCount ? 1 : 0)
        for (let i = 0; i < part.deletions; i++) {
          yield { hunk, old: old++, anchor: newAnchor, text: file.deletionLines[part.deletionLineIndex + i] }
        }
        for (let i = 0; i < part.additions; i++) {
          yield { hunk, next: next++, anchor: oldAnchor, text: file.additionLines[part.additionLineIndex + i] }
        }
      }
    }
  }
}

function point(row: Row) {
  const side: SelectionSide = row.next === undefined ? 'deletions' : 'additions'
  const line = row.next ?? row.old!
  const label = (row.next === undefined ? '−' : row.old === undefined ? '+' : '') + line
  return { side, line, label }
}

// T3 reviewCommentContext.ts formats a selected excerpt as a unified hunk.
// Keep separate headers across gaps so no omitted lines are implied.
function excerpt(rows: Row[]) {
  const lines: string[] = []
  let start = 0
  while (start < rows.length) {
    const header = lines.length
    lines.push('')
    let old = rows[start]!.anchor ?? 0
    let next = rows[start]!.anchor ?? 0
    let oldCount = 0
    let newCount = 0
    const hunk = rows[start]!.hunk
    while (rows[start]?.hunk === hunk) {
      const row = rows[start++]!
      if (row.old !== undefined) {
        if (oldCount === 0) old = row.old
        oldCount++
      }
      if (row.next !== undefined) {
        if (newCount === 0) next = row.next
        newCount++
      }
      if (row.text === undefined) return null
      const marker = row.next === undefined ? '-' : row.old === undefined ? '+' : ' '
      lines.push(marker + row.text.replace(/\n$/, ''))
    }
    lines[header] = `@@ -${old},${oldCount} +${next},${newCount} @@`
  }
  return lines.join('\n')
}

/** Resolve against one displayed section only. Never guess a side or snap to a nearby row. */
export function selectDiffComment(
  file: FileDiffMetadata,
  sectionIndex: number,
  range: SelectedLineRange
): DiffCommentSelection | null {
  if (!Number.isSafeInteger(sectionIndex) || sectionIndex < 0) return null
  if (![range.start, range.end].every((line) => Number.isSafeInteger(line) && line > 0)) return null
  const rows: Row[] = []
  const endSide = range.endSide ?? range.side
  let foundStart = false
  let foundEnd = false
  for (const row of unifiedRows(file)) {
    const { line, side } = point(row)
    const start = line === range.start && (!range.side || side === range.side)
    const end = line === range.end && (!endSide || side === endSide)
    if ((start && foundStart) || (end && foundEnd)) return null
    if (start || end || foundStart !== foundEnd) rows.push(row)
    foundStart ||= start
    foundEnd ||= end
  }
  if (!foundStart || !foundEnd) return null
  const first = point(rows[0]!)
  const last = point(rows.at(-1)!)
  const diff = excerpt(rows)
  if (!diff) return null
  return {
    sectionIndex,
    startLine: first.line,
    endLine: last.line,
    startSide: first.side,
    endSide: last.side,
    label: rows.length === 1 ? first.label : `${first.label}–${last.label}`,
    diff
  }
}
