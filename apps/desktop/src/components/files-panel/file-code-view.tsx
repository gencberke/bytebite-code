import { CodeView, type CodeViewHandle } from '@pierre/diffs/react'
import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { FileCodePosition } from './files-view'

const skin = `
  :host {
    color-scheme: inherit;
    --diffs-bg: transparent;
    --diffs-light-bg: var(--editor-surface);
    --diffs-dark-bg: var(--editor-surface);
    --diffs-light: var(--chat-code-foreground);
    --diffs-dark: var(--chat-code-foreground);
    --diffs-fg-number: var(--chat-foreground-faint);
    --diffs-font-family: var(--font-mono);
    --diffs-font-size: var(--text-chat-code);
    --diffs-line-height: calc(var(--text-chat-code) * var(--text-chat-code--line-height));
  }
  pre, [data-code], [data-gutter] { background: transparent; }
  [data-selected-line] { background: var(--accent) !important; }
  [data-line] { padding-inline: calc(var(--spacing) * 2) calc(var(--spacing) * 3); }
  [data-line] span { filter: grayscale(1); }
  [data-overflow=wrap] { --diffs-scrollbar-gutter-override: 0px; }
  [data-overflow=wrap] [data-code] { overflow: clip; scrollbar-gutter: auto; }
`

export function FileCodeView({
  path,
  text,
  wrap,
  highlight,
  total,
  position
}: {
  path: string
  text: string
  wrap: boolean
  highlight?: { from: number; to: number }
  total: number
  position?: FileCodePosition
}) {
  const view = useRef<CodeViewHandle<undefined, undefined>>(null)
  const container = useRef<HTMLDivElement>(null)
  const version = useRef(0)
  const latest = useRef(position)
  latest.current = position
  const [lineHeight, setLineHeight] = useState<number>()
  const measure = useCallback((node: HTMLDivElement | null) => {
    container.current = node
    if (!node) return
    const height = Number.parseFloat(getComputedStyle(node).lineHeight)
    if (Number.isFinite(height) && height > 0) setLineHeight(height)
  }, [])
  const items = useMemo(() => {
    // Pierre splits after LF and suppresses a final empty row. Keep the engine's line positions.
    const lines = text.replace(/\r(?!\n)/g, '\n')
    const contents = lines === '' || lines.endsWith('\n') ? lines + '\n' : lines
    return [{ id: path, type: 'file' as const, file: { name: path, contents }, version: ++version.current }]
  }, [path, text])
  const options = useMemo(
    () => ({
      disableFileHeader: true,
      preferredHighlighter: 'shiki-js' as const,
      overflow: wrap ? ('wrap' as const) : ('scroll' as const),
      unsafeCSS: skin,
      itemMetrics: { lineHeight },
      layout: { gap: 0, paddingTop: 4, paddingBottom: 4 }
    }),
    [wrap, lineHeight]
  )
  const reveal = position?.reveal
  const revealLine = reveal === undefined ? undefined : highlight?.from
  useLayoutEffect(() => {
    const current = latest.current
    const anchor = current?.anchor
    const line = revealLine ?? anchor?.line
    if (!line) return
    view.current?.scrollTo({
      type: 'line',
      id: path,
      lineNumber: Math.min(total, line),
      align: revealLine ? 'center' : 'start',
      offset: revealLine ? 0 : -(anchor?.offset ?? 0),
      behavior: 'instant'
    })
    const node = container.current
    if (node) node.scrollLeft = anchor?.left ?? 0
    if (revealLine) current?.remember(anchor, reveal)
  }, [path, items, total, wrap, lineHeight, reveal, revealLine])

  return (
    <CodeView
      ref={view}
      containerRef={measure}
      items={items}
      options={options}
      disableWorkerPool
      selectedLines={highlight ? { id: path, range: { start: highlight.from, end: highlight.to } } : null}
      className="min-h-0 flex-1 overflow-auto bg-editor-surface font-mono text-chat-code text-chat-code-foreground"
      onScroll={() => {
        const node = container.current
        if (!node) return
        const top = node.getBoundingClientRect().top
        for (const host of node.querySelectorAll('diffs-container')) {
          const line = [...(host.shadowRoot?.querySelectorAll<HTMLElement>('[data-line]') ?? [])].find(
            (row) => row.getBoundingClientRect().bottom > top
          )
          if (!line) continue
          latest.current?.remember({
            line: Number(line.dataset.line),
            offset: top - line.getBoundingClientRect().top,
            left: node.scrollLeft
          })
          break
        }
      }}
    />
  )
}
