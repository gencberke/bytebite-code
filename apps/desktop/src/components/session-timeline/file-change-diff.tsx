import { memo, useCallback, useMemo, useState, type ComponentProps, type CSSProperties } from 'react'
import { DEFAULT_VIRTUAL_FILE_METRICS, type SelectedLineRange } from '@pierre/diffs'
import { FileDiff, Virtualizer, WorkerPoolContextProvider } from '@pierre/diffs/react'
import { IconButton } from '@/components/ui/icon-button'
import { PlusIcon } from '@/components/ui/icons'
import { selectDiffComment, type DiffCommentSelection } from './diff-comment-selection'
import type { DiffHunkView } from './timeline-view'
import { diffText } from './diff-lines'
import { parseFileChangePatch } from './file-change-patch'

/** Keep the existing presentation/copy model while the library owns diff layout. */
function patchFromHunks(hunks: DiffHunkView[]) {
  return (
    [
      '--- a/change.txt',
      '+++ b/change.txt',
      ...hunks.map((hunk) => {
        const old = hunk.filter((line) => line.kind !== 'added')
        const next = hunk.filter((line) => line.kind !== 'removed')
        return `@@ -${old[0]?.oldNumber ?? 0},${old.length} +${next[0]?.newNumber ?? 0},${next.length} @@\n${diffText([hunk])}`
      })
    ].join('\n') + '\n'
  )
}

const skin = `
  :host {
    color-scheme: inherit;
    background: transparent;
    --diffs-bg: transparent;
    --diffs-font-family: var(--font-mono);
    --diffs-font-size: var(--text-chat-code);
    --diffs-line-height: calc(var(--text-chat-code) * var(--text-chat-code--line-height));
    --diffs-light-bg: var(--diff-view-background);
    --diffs-dark-bg: var(--diff-view-background);
    --diffs-light: var(--diff-view-foreground);
    --diffs-dark: var(--diff-view-foreground);
    --diffs-fg: var(--diff-view-foreground);
    --diffs-fg-number: var(--chat-foreground-faint);
    --diffs-bg-context: transparent;
    --diffs-bg-context-gutter: transparent;
  }
  pre { background: transparent; }
  [data-code] { padding-block: 0; background: transparent; }
  [data-overflow=wrap] { --diffs-scrollbar-gutter-override: 0px; }
  [data-overflow=wrap] [data-code] { overflow: clip; scrollbar-gutter: auto; }
  [data-gutter] { background: transparent; }
  [data-line], [data-column-number] { color: var(--diff-view-foreground); background: transparent; }
  [data-line-type=change-addition] { background: var(--diff-added-background); }
  [data-line-type=change-deletion] { background: var(--diff-removed-background); }
  [data-column-number] { box-sizing: border-box; min-width: var(--bytebite-code-diff-gutter); padding: 0 calc(var(--spacing) * 2) 0 0; border: 0; color: var(--chat-foreground-faint); }
  [data-column-number][data-line-type=change-addition] { background: var(--diff-added-gutter); color: var(--chat-foreground); }
  [data-column-number][data-line-type=change-deletion] { background: var(--diff-removed-gutter); color: var(--chat-foreground); }
  [data-line-number-content] { min-width: 0; }
  [data-line] { padding-inline: calc(var(--spacing) * 4) calc(var(--spacing) * 3); }
  [data-line]::before { left: var(--spacing); color: var(--diff-view-foreground) !important; }
  [data-separator=simple] { height: var(--diffs-line-height); min-height: var(--diffs-line-height); background: transparent; border: 0; margin: 0; padding: 0; }
  [data-gutter] > [data-separator=simple]::before { content: '⋯'; color: var(--chat-foreground-faint); width: var(--bytebite-code-diff-gutter); text-align: center; display: block; }
`
const options = {
  diffStyle: 'unified',
  diffIndicators: 'classic',
  disableFileHeader: true,
  overflow: 'wrap',
  hunkSeparators: 'simple',
  lineDiffType: 'none',
  preferredHighlighter: 'shiki-js',
  unsafeCSS: skin,
  onPostRender(node: HTMLElement) {
    for (const gap of node.shadowRoot?.querySelectorAll('[data-gutter] > [data-separator=simple]') ?? []) {
      gap.setAttribute('role', 'separator')
      gap.setAttribute('aria-label', 'Lines not shown')
    }
  }
} as const

const emptyHunks: DiffHunkView[] = []

// Pierre's pool path builds plain-text rows for the requested range. Our patches
// are always plain text, so the local manager needs no background workers.
const plainDiffPool = {
  poolSize: 0,
  workerFactory() {
    throw new Error('Plain diffs do not create workers')
  }
}
const plainDiffRenderOptions = {
  lineDiffType: options.lineDiffType,
  preferredHighlighter: options.preferredHighlighter
}
const virtualizerConfig = { overscrollSize: 300 }

const commentSkin =
  skin +
  `
  [data-column-number] { min-width: calc(var(--bytebite-code-diff-gutter) + var(--spacing-control-2xs)); }
  [data-gutter-utility-slot] { left: 0; right: auto; justify-content: flex-start; z-index: 1; }
  [data-selected-line] { background-image: linear-gradient(var(--selection), var(--selection)); }
`

function CommentableDiff({
  fileDiff,
  options,
  metrics,
  sectionIndex,
  onComment
}: Pick<ComponentProps<typeof FileDiff>, 'fileDiff' | 'options' | 'metrics'> & {
  sectionIndex: number
  onComment: (selection: DiffCommentSelection) => void
}) {
  // Never reuse coordinates when refreshed content occupies the same section.
  const [selection, setSelection] = useState<{ file: typeof fileDiff; range: SelectedLineRange }>()
  if (selection && selection.file !== fileDiff) setSelection(undefined)
  const selected = selection?.file === fileDiff ? selection.range : null
  const interactive = useMemo(() => {
    const select = (range: SelectedLineRange | null) => setSelection(range ? { file: fileDiff, range } : undefined)
    return {
      ...options,
      unsafeCSS: commentSkin,
      enableGutterUtility: true,
      enableLineSelection: true,
      onLineSelectionChange: select,
      onLineSelectionEnd: select
    }
  }, [fileDiff, options])

  return (
    <FileDiff
      fileDiff={fileDiff}
      options={interactive}
      metrics={metrics}
      selectedLines={selected}
      renderGutterUtility={(getHoveredLine) => (
        <IconButton
          label="Add comment"
          size="2xs"
          variant="default"
          onClick={() => {
            const line = getHoveredLine()
            const range = selected ?? (line && { start: line.lineNumber, end: line.lineNumber, side: line.side })
            if (!range) return
            const comment = selectDiffComment(fileDiff, sectionIndex, range)
            if (!comment) return
            setSelection(undefined)
            onComment(comment)
          }}
        >
          <PlusIcon />
        </IconButton>
      )}
    />
  )
}

/** A file-local virtualizer; the conversation retains its own scroll ownership. */
export const FileChangeDiff = memo(function FileChangeDiff({
  hunks = emptyHunks,
  patch,
  wrap = true,
  surface = 'chat',
  onComment
}: {
  hunks?: DiffHunkView[]
  patch?: string
  wrap?: boolean
  surface?: 'chat' | 'editor'
  onComment?: (selection: DiffCommentSelection) => void
}) {
  const [lineHeight, setLineHeight] = useState<number>()
  const measure = useCallback((node: HTMLDivElement | null) => {
    if (node) setLineHeight(Number.parseFloat(getComputedStyle(node).lineHeight))
  }, [])
  const sections = useMemo(() => parseFileChangePatch(patch ?? patchFromHunks(hunks)), [hunks, patch])
  const widest = useMemo(
    () =>
      sections
        .flatMap((file) => file.hunks)
        .reduce(
          (width, hunk) =>
            Math.max(
              width,
              String(hunk.additionStart + Math.max(0, hunk.additionCount - 1)).length,
              String(hunk.deletionStart + Math.max(0, hunk.deletionCount - 1)).length
            ),
          1
        ),
    [sections]
  )
  const style = useMemo(
    () =>
      ({
        '--bytebite-code-diff-gutter': `${widest + 2}ch`,
        '--diff-view-background': surface === 'editor' ? 'var(--editor-surface)' : 'var(--chat-code-surface)',
        '--diff-view-foreground': surface === 'editor' ? 'var(--foreground)' : 'var(--chat-code-foreground)'
      }) as CSSProperties,
    [widest, surface]
  )
  const displayOptions = useMemo(
    () => ({ ...options, overflow: wrap ? ('wrap' as const) : ('scroll' as const) }),
    [wrap]
  )
  const metrics = useMemo(
    () =>
      lineHeight
        ? {
            ...DEFAULT_VIRTUAL_FILE_METRICS,
            lineHeight,
            // Row-sized batches avoid 1.6.4 rounding the final short hunk out of view.
            hunkLineCount: 1,
            hunkSeparatorHeight: lineHeight,
            spacing: 0,
            paddingTop: 0,
            paddingBottom: 0
          }
        : undefined,
    [lineHeight]
  )
  return (
    <div
      ref={measure}
      data-slot="diff-lines"
      style={style}
      className={
        surface === 'editor'
          ? 'py-1 font-mono text-chat-code text-foreground'
          : 'surface-inset overflow-hidden py-1 font-mono text-chat-code text-chat-code-foreground'
      }
    >
      <Virtualizer className="max-h-72 overflow-auto" config={virtualizerConfig}>
        {sections.length === 0 ? (
          <p role="status" className="px-3 py-2 text-xs text-muted-foreground">
            Line diff unavailable.
          </p>
        ) : metrics ? (
          <WorkerPoolContextProvider poolOptions={plainDiffPool} highlighterOptions={plainDiffRenderOptions}>
            {sections.map((file, index) =>
              onComment ? (
                <CommentableDiff
                  key={index}
                  fileDiff={file}
                  sectionIndex={index}
                  options={displayOptions}
                  metrics={metrics}
                  onComment={onComment}
                />
              ) : (
                <FileDiff key={index} fileDiff={file} options={displayOptions} metrics={metrics} />
              )
            )}
          </WorkerPoolContextProvider>
        ) : null}
      </Virtualizer>
    </div>
  )
})
