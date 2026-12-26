import { registerCustomTheme } from '@pierre/diffs'
import { CodeView, type CodeViewHandle } from '@pierre/diffs/react'
import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { FileCodePosition } from './files-view'

const syntax = (foreground: string, scope: string[]) => ({ scope, settings: { foreground } })

/**
 * The syntax theme of a highlighted file: keywords, types, functions, strings, numbers and
 * constants in the `--syntax-*` hues (main.css); plain code, punctuation and operators in the
 * code foreground; comments a step back. Every color is a token, so light and dark follow the
 * app's theme and the code stays readable on the editor surface and on a highlighted line.
 */
export const codeTheme = 'bytebite-code-syntax'
registerCustomTheme(
  codeTheme,
  async () => ({
    name: codeTheme,
    type: 'dark',
    colors: { 'editor.foreground': 'var(--chat-code-foreground)', 'editor.background': 'transparent' },
    tokenColors: [
      { settings: { foreground: 'var(--chat-code-foreground)' } },
      syntax('var(--syntax-keyword)', [
        'keyword',
        'storage',
        'variable.language',
        'entity.name.tag',
        'markup.heading',
        'keyword.operator.new',
        'keyword.operator.expression',
        'keyword.operator.word'
      ]),
      // Operators and punctuation read as part of the plain code, as in the monochrome view.
      syntax('var(--chat-code-foreground)', ['keyword.operator', 'punctuation']),
      syntax('var(--syntax-type)', [
        'entity.name.type',
        'entity.name.class',
        'entity.other.inherited-class',
        'support.type',
        'support.class'
      ]),
      syntax('var(--syntax-function)', [
        'entity.name.function',
        'support.function',
        'meta.decorator',
        'markup.underline.link'
      ]),
      syntax('var(--syntax-string)', [
        'string',
        'punctuation.definition.string',
        'constant.other.symbol',
        'markup.inline.raw'
      ]),
      syntax('var(--syntax-number)', ['constant.numeric', 'constant.language', 'constant.character.escape']),
      syntax('var(--syntax-constant)', [
        'variable.other.constant',
        'variable.other.enummember',
        'support.constant',
        'entity.name.namespace',
        'entity.name.type.namespace',
        'entity.other.attribute-name',
        'support.type.property-name'
      ]),
      syntax('var(--chat-foreground-faint)', ['comment', 'punctuation.definition.comment'])
    ]
  }),
  'textmate'
)

/**
 * Pierre counts lines as the engine does (LF, CRLF and a lone CR each end one; a final line
 * break starts an empty last line), so the text passes unchanged apart from lone CRs, which the
 * highlighter would not split.
 */
export const codeFile = (path: string, text: string) => ({ name: path, contents: text.replace(/\r(?!\n)/g, '\n') })

const skin = `
  :host {
    color-scheme: inherit;
    --diffs-bg: transparent;
    --diffs-light-bg: var(--editor-surface);
    --diffs-dark-bg: var(--editor-surface);
    --diffs-light: var(--chat-code-foreground);
    --diffs-dark: var(--chat-code-foreground);
    --diffs-fg-number: var(--chat-foreground-faint);
    --diffs-selection-number-fg: var(--chat-foreground);
    --diffs-font-family: var(--font-mono);
    --diffs-font-size: var(--text-chat-code);
    --diffs-line-height: calc(var(--text-chat-code) * var(--text-chat-code--line-height));
  }
  pre, [data-code], [data-gutter] { background: transparent; }
  [data-selected-line] { background: var(--accent) !important; }
  [data-column-number][data-selected-line] { color: var(--chat-foreground); }
  [data-line] { padding-inline: calc(var(--spacing) * 2) calc(var(--spacing) * 3); }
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
  const items = useMemo(
    () => [{ id: path, type: 'file' as const, file: codeFile(path, text), version: ++version.current }],
    [path, text]
  )
  const options = useMemo(
    () => ({
      disableFileHeader: true,
      theme: codeTheme,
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
    if (revealLine) {
      // Keep the revealed line centered when the stored anchor is restored
      // with align start: its offset is negative of the line's distance below
      // the viewport top.
      const height = lineHeight ?? (node ? Number.parseFloat(getComputedStyle(node).lineHeight) : NaN)
      const centered =
        node && Number.isFinite(height) && height > 0 && node.clientHeight > 0
          ? Math.max(0, (node.clientHeight - height) / 2)
          : 0
      current?.remember({ line: Math.min(total, revealLine), offset: -centered, left: node?.scrollLeft ?? 0 }, reveal)
    }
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
