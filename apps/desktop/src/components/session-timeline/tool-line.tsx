import {
  BookOpenIcon,
  FolderIcon,
  GlobeIcon,
  McpIcon,
  PencilIcon,
  SearchIcon,
  TerminalIcon,
  ToolsIcon
} from '@/components/ui/icons'
import { useContext, useId, useLayoutEffect, useMemo, useRef } from 'react'
import { cn } from '@/lib/class-names'
import { Button } from '@/components/ui/button'
import { CopyButton } from './copy-button'
import { DisclosureRow } from './disclosure-row'
import { OpenFileContext } from './file-reference'
import { FileTargetLink } from './file-target-link'
import { readableJson, terminalText } from './readable-output'
import { prepareOutputLayout, type OutputLayoutKey } from './repeated-output-layout'
import { useFold, useTimelineDetail } from './timeline-detail'
import type { ReactNode } from 'react'
import type { ToolCallKind, ToolCallView } from './timeline-view'

export const toolKindIcon: Record<ToolCallKind, typeof ToolsIcon> = {
  command: TerminalIcon,
  read: BookOpenIcon,
  list: FolderIcon,
  search: SearchIcon,
  edit: PencilIcon,
  create: PencilIcon,
  web: GlobeIcon,
  mcp: McpIcon,
  other: ToolsIcon
}

function ToolCallResult({ call }: { call: ToolCallView }) {
  if (call.status === 'running') {
    return call.intent ? <span className="shrink-0 text-xs">running</span> : null
  }
  const failedExit = call.exitCode !== undefined && call.exitCode !== 0
  return (
    <span className="flex shrink-0 items-center gap-2 text-xs tabular-nums">
      {call.status === 'interrupted' && <span>interrupted</span>}
      {call.status === 'declined' && <span>declined</span>}
      {call.status === 'unknown' && <span>outcome unconfirmed</span>}
      {/* Claude reports a failed tool without an exit code; the line still says so. */}
      {call.status === 'failed' && !failedExit && <span className="text-destructive">failed</span>}
      {call.exitCode !== undefined && (
        <span className={cn(failedExit && 'text-destructive')}>exit {call.exitCode}</span>
      )}
      {call.durationLabel && <span>{call.durationLabel}</span>}
    </span>
  )
}

/** One tool call inside a run: icon, verb, target, then exit code and duration. Opens to its command and output. */
export function ToolLine({
  call,
  defaultExpanded,
  hasContent,
  renderDetails
}: {
  call: ToolCallView
  defaultExpanded?: boolean
  hasContent?: boolean
  renderDetails?(): ReactNode
}) {
  // Command output follows its own detail setting (X20).
  const level = useTimelineDetail().commandOutput
  const [expanded, setExpanded] = useFold(defaultExpanded ?? level === 'open')
  const Icon = toolKindIcon[call.kind]
  const failed = call.status === 'failed'
  const hasDetail = hasContent ?? Boolean(call.command || call.input || call.output)
  // A named file opens from its name; the rest of the row still folds.
  const canOpen = useContext(OpenFileContext) !== undefined
  const linked = canOpen && !call.intent && call.path !== undefined

  const label = call.intent ? (
    <span className="min-w-0 truncate text-chat-foreground">{call.intent}</span>
  ) : (
    <>
      <span className="shrink-0">{call.verb}</span>
      {linked ? (
        <FileTargetLink path={call.path!} className="text-chat-foreground">
          {call.target}
        </FileTargetLink>
      ) : (
        <span className="min-w-0 truncate text-chat-foreground">{call.target}</span>
      )}
    </>
  )
  const icon = <Icon aria-hidden="true" className={cn('size-3.5', failed && 'text-destructive/70')} />

  return (
    <div data-slot="tool-line" aria-busy={call.status === 'running' || undefined} className="flex flex-col">
      {hasDetail ? (
        <DisclosureRow
          expanded={expanded}
          onToggle={() => setExpanded(!expanded)}
          icon={icon}
          trailing={<ToolCallResult call={call} />}
          nested={linked}
        >
          {label}
        </DisclosureRow>
      ) : (
        <div className="flex min-h-control-sm min-w-0 items-center gap-2 px-1 text-sm text-chat-foreground-faint">
          <span className="flex min-w-0 flex-1 items-center gap-1">
            <span className="flex size-4 shrink-0 items-center justify-center">{icon}</span>
            <span className="flex min-w-0 flex-1 items-center gap-2">{label}</span>
          </span>
          <ToolCallResult call={call} />
          <span className="size-3.5 shrink-0" />
        </div>
      )}
      {expanded && hasDetail && (
        <div className="mt-1 mb-2 ml-6 flex flex-col gap-2">
          {renderDetails ? (
            renderDetails()
          ) : (
            <ToolDetailContent command={call.command} input={call.input} output={call.output} failed={failed} />
          )}
        </div>
      )}
    </div>
  )
}

const OUTPUT_SEGMENT_LINES = 256
// Blank-line-heavy output still needs a bounded number of DOM nodes.
const OUTPUT_SEGMENT_MIN_LENGTH = 16 * 1024
const OUTPUT_SEGMENT_THRESHOLD = 64 * 1024
// ui-check-ignore arbitrary-value: four extra cells keep complete 64-column lines inside the paint boundary.
const OUTPUT_NARROW_CONTAINMENT = '@min-[68ch]/command-output:[content-visibility:auto]'
// ui-check-ignore arbitrary-value: four extra cells keep complete 128-column lines inside the paint boundary.
const OUTPUT_WIDE_CONTAINMENT = '@min-[132ch]/command-output:[content-visibility:auto]'

type OutputSegment = { value: string; lines: number; containment?: string }

function outputSegments(text: string, previous: OutputSegment[] | null) {
  if (text.length < OUTPUT_SEGMENT_THRESHOLD) return null
  const segments: OutputSegment[] = []
  let start = 0
  // An append can extend the last line, even a CRLF split across updates.
  // Reuse the closed blocks' boundaries and wrapping decisions only. Slice
  // the current text so old substrings never pin a series of larger bodies.
  for (let i = 0; previous && i < previous.length - 1; i++) {
    const block = previous[i]!
    const end = start + block.value.length
    const value = text.slice(start, end)
    if (value !== block.value) break
    segments.push(block === previous[i - 1] ? segments[i - 1]! : { ...block, value })
    start = end
  }
  while (start < text.length) {
    let end = start
    let lines = 0
    let longestLine = 0
    while (end < text.length && (lines < OUTPUT_SEGMENT_LINES || end - start < OUTPUT_SEGMENT_MIN_LENGTH)) {
      const newline = text.indexOf('\n', end)
      const lineEnd = newline < 0 ? text.length : newline - Number(text.charCodeAt(newline - 1) === 13)
      longestLine = Math.max(longestLine, lineEnd - end)
      end = newline < 0 ? text.length : newline + 1
      lines++
    }
    const value = text.slice(start, end)
    const adjacent = segments.at(-1)
    // Reuse one decoded value for adjacent identical blocks before rendering their text.
    if (adjacent?.value === value) {
      segments.push(adjacent)
      start = end
      continue
    }
    // Intrinsic height counts logical lines. The whole line must fit to preserve scroll geometry.
    const ascii = longestLine <= 128 && !/[^ -~\r\n]|\r(?!\n)/.test(value)
    const containment = ascii ? (longestLine <= 64 ? OUTPUT_NARROW_CONTAINMENT : OUTPUT_WIDE_CONTAINMENT) : undefined
    segments.push({ value, lines, containment })
    start = end
  }
  return segments.length > 1 ? segments : null
}

export function ToolDetailContent({
  command,
  input,
  output,
  failed,
  outputDeleted = false,
  outputDroppedBytes = 0,
  copyDisabled = false,
  layoutKey,
  settledOutput = false,
  status,
  onRetryOutput
}: {
  command?: string
  input?: string
  output?: string
  failed: boolean
  outputDeleted?: boolean
  outputDroppedBytes?: number
  copyDisabled?: boolean
  layoutKey?: OutputLayoutKey
  settledOutput?: boolean
  onRetryOutput?: () => void
  status?: { message: string } | { error: string }
}) {
  const prefix = outputDroppedBytes
    ? `[Output truncated: ${outputDroppedBytes === 4294967295 ? 'at least ' : ''}${outputDroppedBytes} bytes dropped]\n`
    : ''
  const literal = prefix + (output ?? '')
  const displayed = useMemo(() => {
    const text = terminalText(output ?? '', { collapseCarriageReturns: command !== undefined })
    return prefix + (settledOutput ? readableJson(text) : text)
  }, [prefix, output, settledOutput, command])
  const previous = useRef<OutputSegment[] | null>(null)
  const segments = useMemo(() => outputSegments(displayed, previous.current), [displayed])
  const pre = useRef<HTMLPreElement>(null)
  const outputWasShown = useRef(false)
  const outputId = useId()
  const showingOutput = Boolean(displayed)
  useLayoutEffect(() => {
    previous.current = settledOutput ? null : segments
    const firstLayout = showingOutput && !outputWasShown.current
    outputWasShown.current = showingOutput
    // Measuring a shortened layout can clamp a reader's scroll in an already open output.
    if (!firstLayout || !settledOutput || !segments || !pre.current) return
    return prepareOutputLayout(pre.current, segments, layoutKey)
  }, [segments, settledOutput, showingOutput, layoutKey])
  const request = useMemo(() => (input === undefined ? command : readableJson(input)), [input, command])
  if (outputDeleted) status = { message: 'Output deleted to save space' }
  if (!request && !displayed && !status) return null
  // One well with the command or tool input above the output.
  return (
    <div className="surface-inset flex flex-col">
      <div className="flex items-start">
        {request ? (
          <pre
            aria-label={input === undefined ? undefined : 'Tool input'}
            className={cn(
              'min-w-0 flex-1 overflow-x-auto px-3 py-2 font-mono text-chat-code whitespace-pre-wrap text-chat-code-foreground',
              input !== undefined && 'max-h-64 overflow-y-auto'
            )}
          >
            {request}
          </pre>
        ) : (
          <span className="flex-1" />
        )}
        {displayed ? (
          <CopyButton text={literal} label="Copy output" disabled={copyDisabled} className="m-1 shrink-0" />
        ) : null}
      </div>
      {status ? (
        <div className="flex items-center gap-2 px-3 py-2">
          <p role="status" className="min-w-0 text-xs text-chat-foreground-faint">
            {'error' in status ? `Could not read output. ${status.error}` : status.message}
          </p>
          {'error' in status && onRetryOutput ? (
            <Button variant="ghost" size="xs" onClick={onRetryOutput}>
              Retry
            </Button>
          ) : null}
        </div>
      ) : null}
      {displayed && (
        <pre
          id={settledOutput && segments ? outputId : undefined}
          ref={pre}
          className={cn(
            'max-h-64 overflow-auto px-3 pb-2 font-mono text-chat-code whitespace-pre-wrap',
            segments && '@container/command-output tabular-nums',
            failed ? 'text-destructive' : 'text-chat-foreground-faint'
          )}
        >
          {segments
            ? segments.map(({ value, lines, containment }, index) => (
                <span
                  // These are layout slots of one text body. A trim can shift every string offset.
                  key={index}
                  className={cn('block', containment)}
                  style={containment ? { containIntrinsicBlockSize: `auto calc(${lines} * 1lh)` } : undefined}
                >
                  {value}
                </span>
              ))
            : displayed}
        </pre>
      )}
    </div>
  )
}
