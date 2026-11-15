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
  const positions = visible.map((id) => rows.findIndex((row) => row.id === id)).filter((index) => index >= 0)
  if (!positions.length) return rows.map((row) => row.id)
  const first = Math.max(0, Math.min(...positions) - overscan)
  const last = Math.min(rows.length, Math.max(...positions) + overscan + 1)
  const keep = new Set(rows.slice(first, last).map((row) => row.id))
  // Adjacent cursor pages normally do not overlap. Around/latest windows can;
  // retaining their complete descriptor page keeps both opaque edges usable.
  for (const window of page.windows()) {
    if (window.ids.some((id) => keep.has(id))) for (const id of window.ids) keep.add(id)
  }
  return rows.filter((row) => keep.has(row.id)).map((row) => row.id)
}
