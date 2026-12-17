import type { HistoryPageState } from './history-page-state'

/** Boundary cursors come from the outermost retained page, including end pages. */
export function historyEdges<T extends { id: string; position: number }>(page: HistoryPageState<T>) {
  const windows = page.windows()
  const first = [...windows].sort(
    (a, b) =>
      (page.entry(a.ids[0] ?? '')?.position ?? Infinity) - (page.entry(b.ids[0] ?? '')?.position ?? Infinity) ||
      b.sequence - a.sequence
  )[0]
  const last = [...windows].sort(
    (a, b) =>
      (page.entry(b.ids.at(-1) ?? '')?.position ?? -1) - (page.entry(a.ids.at(-1) ?? '')?.position ?? -1) ||
      b.sequence - a.sequence
  )[0]
  return { first, last }
}

/** Retain the viewport plus adjacent rows, preserving whole page cursor boundaries. */
export function historyWindowIds<T extends { id: string; position: number }>(
  page: HistoryPageState<T>,
  visible: string[],
  overscan = 2
) {
  const rows = page.entries()
  const positions = visible.map((id) => page.indexOf(id)).filter((index) => index >= 0)
  if (!positions.length) return rows.map((row) => row.id)
  // Each reached row keeps its own neighbours; rows between two reached ones (the folded middle of
  // a run) are not kept merely for lying between them.
  const keep = new Set<string>()
  for (const position of positions)
    for (const row of rows.slice(Math.max(0, position - overscan), position + overscan + 1)) keep.add(row.id)
  // Adjacent cursor pages normally do not overlap. Around/latest windows can;
  // retaining their complete descriptor page keeps both opaque edges usable.
  for (const window of page.windows()) {
    if (window.ids.some((id) => keep.has(id))) for (const id of window.ids) keep.add(id)
  }
  return rows.filter((row) => keep.has(row.id)).map((row) => row.id)
}

/**
 * Rows a viewport reaches through their display markers. A row without a marker of its own (a call
 * folded under its run's header) belongs to the marker before it. A folded run stands for its first
 * and its last resident row: retention keeps the pages at both ends of the run and may release the
 * pages in between, which become a gap that loads again once the run is displayed (GEN-160).
 * A marker that displays every row up to another (`through`, such as a group of subagent lines)
 * reaches all of them, so none of its lines is released while it is in reach.
 */
export function historyReachedIds<T extends { id: string; position: number }>(
  page: HistoryPageState<T>,
  visible: string[],
  marked: Set<string>,
  through?: ReadonlyMap<string, string>
) {
  const rows = page.entries()
  const reached = new Set<string>()
  for (const id of visible) {
    const start = page.indexOf(id)
    if (start < 0) continue
    let end = start
    const last = through?.get(id)
    const shown = last === undefined ? -1 : page.indexOf(last)
    for (; end < shown; end++) reached.add(rows[end]!.id)
    while (end + 1 < rows.length && !marked.has(rows[end + 1]!.id)) end++
    reached.add(rows[start]!.id).add(rows[end]!.id)
  }
  return [...reached]
}

/** Whether `row` stands only for itself, rather than heading rows folded under it. */
export function historyRowDisplayed<T extends { id: string; position: number }>(
  page: HistoryPageState<T>,
  id: string,
  marked: Set<string>
) {
  if (!marked.has(id)) return false
  const index = page.indexOf(id)
  const next = page.entries()[index + 1]
  return index >= 0 && (!next || marked.has(next.id))
}

/**
 * Unread ranges between resident pages. Pages read from each other's cursors are adjacent; any other
 * pair of pages that do not overlap, with newer and older entries on their facing sides, has a gap.
 */
export function historyGaps<T extends { id: string; position: number }>(page: HistoryPageState<T>) {
  type Window = ReturnType<HistoryPageState<T>['windows']>[number]
  const spans = page
    .windows()
    .map((window) => ({
      window,
      first: page.entry(window.ids[0] ?? '')?.position,
      last: page.entry(window.ids.at(-1) ?? '')?.position
    }))
    .filter((span): span is { window: Window; first: number; last: number } => span.first !== undefined)
    .sort((a, b) => a.first - b.first || a.last - b.last)
  const adjacent = (earlier: Window, later: Window) =>
    (later.window.kind === 'after' && later.window.cursor === earlier.afterCursor) ||
    (earlier.window.kind === 'before' && earlier.window.cursor === later.beforeCursor)
  const gaps: Array<{ earlier: Window; later: Window }> = []
  let frontier: (typeof spans)[number] | undefined
  for (const span of spans) {
    if (
      frontier &&
      span.first > frontier.last &&
      frontier.window.hasNewer &&
      frontier.window.afterCursor &&
      span.window.hasOlder &&
      span.window.beforeCursor &&
      !adjacent(frontier.window, span.window)
    )
      gaps.push({ earlier: frontier.window, later: span.window })
    if (!frontier || span.last > frontier.last) frontier = span
  }
  return gaps
}
