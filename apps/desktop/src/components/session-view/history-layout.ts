import { createContext, useContext, useLayoutEffect } from 'react'

const trace: Array<Record<string, unknown>> = []
if (import.meta.env?.VITE_BYTEBITE_CODE_ACCEPTANCE === '1')
  Object.defineProperty(window, '__BYTEBITE_CODE_SCROLL_TRACE__', { get: () => trace.slice() })
/** Bounded acceptance diagnostics; never input to scrolling or cache behavior. */
export function traceHistoryLayout(kind: string, values: Record<string, unknown>) {
  if (import.meta.env?.VITE_BYTEBITE_CODE_ACCEPTANCE !== '1') return
  trace.push({ time: performance.now(), kind, ...values })
  if (trace.length > 1024) trace.shift()
}

/** WebKit ranges around display:contents include unrelated flex-line boxes. */
export function historyEntryBounds(entry: Element): DOMRect {
  if (!entry.classList.contains('contents')) return entry.getBoundingClientRect()
  const boxes = [...entry.children].map(historyEntryBounds).filter((box) => box.height > 0)
  if (!boxes.length) return entry.getBoundingClientRect()
  const left = Math.min(...boxes.map((box) => box.left)),
    top = Math.min(...boxes.map((box) => box.top)),
    right = Math.max(...boxes.map((box) => box.right)),
    bottom = Math.max(...boxes.map((box) => box.bottom))
  return DOMRect.fromRect({ x: left, y: top, width: right - left, height: bottom - top })
}

/** Nested content settles its layout before measuring residency or interpreting scroll. */
export const HistoryLayout = createContext<
  | {
      settle(scroll?: Event): void
      automatic(top: number): boolean
      /** Hold a visible row while its collection inserts earlier entries above it. */
      keepEntry(entry: HTMLElement, range: HTMLElement): (() => void) | undefined
      /** Whether the conversation follows its end; any upward move of the reader releases it. */
      following(): boolean
      /** A visible continuation in open live work prevents the loaded end from reclaiming the reader. */
      observeNewerEdge(inView: (viewport: DOMRect) => boolean): () => void
      /** A specific task is being located before its viewport can be measured. */
      navigating?(): boolean
      /** Calls `listener` whenever the conversation's layout settles, such as after a run opens. */
      observe(listener: () => void): () => void
    }
  | undefined
>(undefined)

export function useHistoryLayout(revision: unknown) {
  const layout = useContext(HistoryLayout)
  useLayoutEffect(() => layout?.settle(), [layout, revision])
  return layout
}
