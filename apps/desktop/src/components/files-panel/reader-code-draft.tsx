// DRAFT, not approved (owner asked for it on 2027-01-01): code as the redesigned Files tab and the conversation's
// edits would both show it. Wrapped lines hang under their own code, indents carry a thin guide,
// and changed lines are marked in place. Nothing in the app uses it yet.
import { useEffect, useMemo, useState, type CSSProperties, type ReactNode } from 'react'
import { highlightCode } from '@/components/session-timeline/chat-syntax'
import { IconButton } from '@/components/ui/icon-button'
import { PlusIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'

export type ReaderLineView = {
  text: string
  /** Absent on a removed line: it is no longer in the file. */
  number?: number
  change?: 'added' | 'removed'
  /** Lines were left out before this one. */
  gap?: boolean
}

const languages: Record<string, string> = { mjs: 'js', cjs: 'js', jsonl: 'json', h: 'c', css: 'css' }
export const languageOf = (path: string) => {
  const extension = path.split('.').at(-1)?.toLowerCase() ?? ''
  return languages[extension] ?? extension
}

/** The highlighter colors the text as a whole; this cuts its runs back into lines. */
function runsByLine(runs: ReactNode[]) {
  const lines: ReactNode[][] = [[]]
  for (const run of runs) {
    const colored = typeof run === 'object' && run !== null && 'props' in run
    const { children: text, style } = colored
      ? (run.props as { children: string; style?: CSSProperties })
      : { children: String(run), style: undefined }
    text.split('\n').forEach((part, index) => {
      if (index) lines.push([])
      if (!part) return
      const line = lines.at(-1)!
      line.push(
        style ? (
          <span key={line.length} style={style}>
            {part}
          </span>
        ) : (
          part
        )
      )
    })
  }
  return lines
}

function useHighlightedLines(code: string, language: string) {
  const [colored, setColored] = useState<{ code: string; lines: ReactNode[][] }>()
  useEffect(() => {
    const abort = new AbortController()
    void highlightCode(code, language, abort.signal).then((runs) => {
      if (runs && !abort.signal.aborted) setColored({ code, lines: runsByLine(runs) })
    })
    return () => abort.abort()
  }, [code, language])
  return colored?.code === code ? colored.lines : undefined
}

const leading = (text: string) => text.length - text.trimStart().length

/** A blank line continues the guides of the shallower line around it. */
function guideDepths(lines: ReaderLineView[]) {
  const own = lines.map(({ text }) => (text.trim() ? leading(text) : undefined))
  return own.map((depth, index) => {
    if (depth !== undefined) return depth
    const before = own.slice(0, index).findLast((value) => value !== undefined) ?? 0
    const after = own.slice(index).find((value) => value !== undefined) ?? 0
    return Math.min(before, after)
  })
}

export function ReaderCode({
  lines,
  language,
  tinted = true,
  marked,
  onComment,
  commentAfter,
  className
}: {
  lines: ReaderLineView[]
  language: string
  /** Changed lines keep their thin bar; the tint and the removed lines come with "Show changes". */
  tinted?: boolean
  /** The lines a link or a comment points at. */
  marked?: { from: number; to: number }
  onComment?: (line: number) => void
  /** A comment being written, under the last line it is about. */
  commentAfter?: { line: number; editor: ReactNode }
  className?: string
}) {
  const code = useMemo(() => lines.map(({ text }) => text).join('\n'), [lines])
  const colored = useHighlightedLines(code, language)
  const depths = useMemo(() => guideDepths(lines), [lines])
  const unit = useMemo(() => (lines.some(({ text }) => leading(text) === 2) ? 2 : 4), [lines])
  const widest = Math.max(2, ...lines.map(({ number }) => String(number ?? '').length))
  return (
    <div
      data-slot="reader-code"
      style={{ '--reader-gutter': `${widest + 2}ch`, '--reader-unit': `${unit}ch` } as CSSProperties}
      className={cn('py-2 font-mono text-chat-code leading-5 text-chat-code-foreground', className)}
    >
      {lines.map((line, index) => {
        const { number, change } = line
        const on = number !== undefined && marked && number >= marked.from && number <= marked.to
        // Prose wraps to its own edge; code wraps one step further in.
        const hang = leading(line.text) + (language === 'md' ? 0 : unit)
        return (
          <div key={index} role="none">
            {line.gap ? (
              <div className="flex items-center text-chat-foreground-faint" aria-label="Lines not shown">
                <span className="w-(--reader-gutter) shrink-0 pr-2 text-right">⋯</span>
              </div>
            ) : null}
            <div
              data-line={number}
              className={cn(
                'group/line relative flex',
                on
                  ? 'bg-accent'
                  : tinted && change && (change === 'added' ? 'bg-diff-added-background' : 'bg-diff-removed-background')
              )}
            >
              {/* One thin bar says changed, before the eye reaches the tint. */}
              {change ? (
                <span
                  aria-hidden="true"
                  className={cn(
                    'absolute inset-y-0 left-0 w-0.5',
                    change === 'added' ? 'bg-chat-diff-added' : 'bg-chat-diff-removed'
                  )}
                />
              ) : null}
              <span
                className={cn(
                  'w-(--reader-gutter) shrink-0 pr-2 text-right tabular-nums select-none',
                  on ? 'text-chat-foreground' : 'text-chat-foreground-faint'
                )}
              >
                {number}
                {change ? <span className="sr-only">{change}</span> : null}
              </span>
              {onComment && number !== undefined ? (
                <IconButton
                  size="2xs"
                  label={`Comment on line ${number}`}
                  onClick={() => onComment(number)}
                  className={cn(
                    'absolute left-0.5 bg-panel text-foreground',
                    marked?.to !== number &&
                      'can-hover:opacity-0 can-hover:group-hover/line:opacity-100 focus-visible:opacity-100'
                  )}
                >
                  <PlusIcon />
                </IconButton>
              ) : null}
              <span className="relative min-w-0 flex-1 pr-4 pl-2">
                {depths[index]! > 0 ? (
                  <span
                    aria-hidden="true"
                    className="absolute inset-y-0 left-2"
                    style={{
                      width: `${depths[index]}ch`,
                      backgroundImage:
                        'repeating-linear-gradient(to right, var(--border) 0 1px, transparent 1px var(--reader-unit))'
                    }}
                  />
                ) : null}
                <span
                  className="relative block wrap-anywhere whitespace-pre-wrap"
                  style={{ paddingInlineStart: `${hang}ch`, textIndent: `-${hang}ch` }}
                >
                  {line.text ? (colored?.[index] ?? line.text) : ' '}
                </span>
              </span>
            </div>
            {commentAfter && commentAfter.line === number ? (
              <div className="py-2 pr-4 pl-(--reader-gutter) font-sans">{commentAfter.editor}</div>
            ) : null}
          </div>
        )
      })}
    </div>
  )
}

/** "+" and "-" start added and removed lines; "~" stands for lines left out. */
export function readerLines(block: string, first = 1): ReaderLineView[] {
  const lines: ReaderLineView[] = []
  let number = first
  let gap = false
  for (const raw of block.split('\n')) {
    if (raw.startsWith('~')) {
      number = Number(raw.slice(1))
      gap = true
      continue
    }
    const change = raw.startsWith('+') ? 'added' : raw.startsWith('-') ? 'removed' : undefined
    lines.push({ text: raw.slice(1), change, gap, number: change === 'removed' ? undefined : number++ })
    gap = false
  }
  return lines
}
