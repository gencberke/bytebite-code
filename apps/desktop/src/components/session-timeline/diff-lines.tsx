import { Fragment, type CSSProperties } from 'react'
import { cn } from '@/lib/class-names'
import type { DiffHunkView, DiffLineView } from './timeline-view'

const rowTone: Record<DiffLineView['kind'], string> = {
  context: '',
  added: 'bg-diff-added-background',
  removed: 'bg-diff-removed-background'
}

const gutterTone: Record<DiffLineView['kind'], string> = {
  context: 'text-chat-foreground-faint',
  added: 'bg-diff-added-gutter text-chat-foreground',
  removed: 'bg-diff-removed-gutter text-chat-foreground'
}

const sign: Record<DiffLineView['kind'], string> = { context: ' ', added: '+', removed: '-' }

function lineNumber(line: DiffLineView) {
  return line.kind === 'removed' ? line.oldNumber : line.newNumber
}

/**
 * A unified diff body: one number gutter, a sign column and the text, wrapped unless `wrap`
 * is off. Hunks are separated by a gap row.
 */
export function DiffLines({ hunks, wrap = true, className }: { hunks: DiffHunkView[]; wrap?: boolean; className?: string }) {
  const widest = Math.max(1, ...hunks.flat().map((line) => String(lineNumber(line) ?? '').length))
  const gutter = { '--diff-gutter-width': `${widest + 2}ch` } as CSSProperties

  return (
    <div
      data-slot="diff-lines"
      style={gutter}
      className={cn(
        'overflow-auto rounded-lg border border-chat-code-border bg-chat-code-surface py-1 font-mono text-chat-code text-chat-code-foreground',
        className
      )}
    >
      {hunks.map((hunk, hunkIndex) => (
        <Fragment key={hunkIndex}>
          {hunkIndex > 0 && (
            <div className="flex text-chat-foreground-faint" aria-label="Lines not shown">
              <span className="w-(--diff-gutter-width) shrink-0 text-center">⋯</span>
            </div>
          )}
          {hunk.map((line, lineIndex) => (
            <div key={lineIndex} className={cn('flex', !wrap && 'w-max min-w-full', rowTone[line.kind])}>
              <span
                className={cn(
                  'w-(--diff-gutter-width) shrink-0 pr-2 text-right tabular-nums select-none',
                  gutterTone[line.kind]
                )}
              >
                {lineNumber(line)}
              </span>
              <span aria-hidden="true" className="w-3 shrink-0 pl-1 select-none">
                {sign[line.kind]}
              </span>
              <span className={cn('pr-3 pl-1', wrap ? 'min-w-0 flex-1 break-all whitespace-pre-wrap' : 'flex-1 whitespace-pre')}>{line.text || ' '}</span>
            </div>
          ))}
        </Fragment>
      ))}
    </div>
  )
}

/** The patch as unified-diff text, for copying. */
export function diffText(hunks: DiffHunkView[]): string {
  return hunks.map((hunk) => hunk.map((line) => `${sign[line.kind]}${line.text}`).join('\n')).join('\n...\n')
}
