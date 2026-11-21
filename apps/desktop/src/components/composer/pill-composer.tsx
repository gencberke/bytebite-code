// Design (approved 2026-11-21, not yet adopted): the pill composer, layout B "capsules": a
// pill-shaped bar with the session's controls in two capsules beneath it. Not wired to the
// engine; the real composer stays `composer.tsx` until this is adopted.
import { ArrowUp, Plus, Square } from 'lucide-react'
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'
import type { ComposerTurnState, ContextUsageView } from './composer-view'

type PillComposerProps = {
  turn?: ComposerTurnState
  draft?: string
  placeholder?: string
  /** The left capsule: where the work happens (project, branch or workspace). */
  leading: ReactNode
  /** The right capsule: how it runs (access, provider, model and effort, context). */
  trailing: ReactNode
  autoFocus?: boolean
}

/**
 * Geometry: the bar is 64px tall at one line with an 8px padding, so its corner radius is 32
 * and the round buttons inside are 48px (radius 24): concentric. When the draft wraps, the
 * corners keep the 32px curve and the buttons stay at the bottom, still concentric with them.
 * The capsules are 40px with a 4px padding around 32px chips (radii 20 / 16), and the row is
 * inset by the bar's padding, so each capsule's outer edge lines up with the button above it.
 */
export function PillComposer({ turn = 'idle', draft: initialDraft = '', placeholder, leading, trailing, autoFocus }: PillComposerProps) {
  const [draft, setDraft] = useState(initialDraft)
  const textarea = useRef<HTMLTextAreaElement>(null)

  useLayoutEffect(() => {
    const element = textarea.current
    if (!element) return
    element.style.height = 'auto'
    element.style.height = `${element.scrollHeight}px`
  }, [draft])

  return (
    <div data-slot="pill-composer" className="flex flex-col gap-2">
      {/* ui-check-ignore arbitrary-value: half the 64px bar; becomes a radius token when the design is adopted */}
      <div className="flex min-h-16 items-end gap-2 rounded-[32px] p-2 surface-glass transition-control focus-field-within">
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              aria-label="Attach file"
              className="size-12 rounded-full bg-accent p-0 hover:bg-accent-pressed"
            >
              <Plus className="size-5" />
            </Button>
          </TooltipTrigger>
          <TooltipContent side="top">Attach file</TooltipContent>
        </Tooltip>
        <textarea
          ref={textarea}
          value={draft}
          rows={1}
          autoFocus={autoFocus}
          aria-label="Message"
          placeholder={placeholder ?? (turn === 'idle' ? 'Ask anything' : 'Queue a message')}
          onChange={(event) => setDraft(event.target.value)}
          // ui-check-ignore bare-outline-none: the bar shows the focus (focus-field-within)
          className="max-h-42 min-w-0 flex-1 resize-none bg-transparent px-1 py-3 text-sm leading-6 text-chat-foreground-strong outline-none placeholder:text-chat-foreground-faint"
        />
        <SendCircle turn={turn} hasDraft={draft.trim().length > 0} onSend={() => setDraft('')} />
      </div>
      <div className="flex items-center justify-between gap-2 px-2">
        <Capsule className="[&_button]:min-w-0 [&_button]:shrink">{leading}</Capsule>
        <Capsule className="shrink-0">{trailing}</Capsule>
      </div>
    </div>
  )
}

/**
 * A track that groups chips: a tint one step off the canvas, padded so its chips sit concentric.
 * For the design preview it restyles whatever buttons it holds (the existing pickers' outline or xs
 * triggers) into one 32px round chip, so the real pickers keep their menus unchanged. Adopting
 * the design would give the pickers a chip trigger of their own instead.
 */
function Capsule({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <div
      className={cn(
        'flex min-w-0 items-center gap-0.5 rounded-full bg-inset p-1',
        className,
        '[&_button]:h-control-md [&_button]:gap-1.5 [&_button]:rounded-full [&_button]:border-0 [&_button]:px-3[&_button]:text-row [&_button]:font-normal [&_button]:shadow-none',
        '[&_button]:not-hover:not-data-[state=open]:not-aria-expanded:bg-transparent'
      )}
    >
      {children}
    </div>
  )
}

/** A capsule chip that only shows a fact, such as the project or the branch of a running session. */
export function InfoChip({ icon, label }: { icon: ReactNode; label: ReactNode }) {
  return (
    <Button variant="ghost" className="min-w-0 text-chat-foreground-faint hover:text-chat-foreground">
      {icon}
      <span className="truncate">{label}</span>
    </Button>
  )
}

function UsageArc({ fraction }: { fraction: number }) {
  const radius = 6
  const circumference = 2 * Math.PI * radius
  return (
    <svg viewBox="0 0 16 16" className="size-4 -rotate-90" aria-hidden="true">
      <circle cx="8" cy="8" r={radius} fill="none" strokeWidth="2" strokeOpacity={0.2} className="stroke-current" />
      <circle
        cx="8"
        cy="8"
        r={radius}
        fill="none"
        strokeWidth="2"
        strokeLinecap="round"
        strokeDasharray={circumference}
        strokeDashoffset={circumference * (1 - fraction)}
        className="stroke-current"
      />
    </svg>
  )
}

/** How full the context window is, as a ring and a percentage. */
export function ContextChip({ usage }: { usage: ContextUsageView }) {
  const fraction = Math.min(Math.max(usage.fraction ?? 0, 0), 1)
  const percent = Math.round(fraction * 100)
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          variant="ghost"
          aria-label={`Context ${percent}% used`}
          className={cn('tabular-nums text-chat-foreground-faint', fraction >= 0.9 && 'text-destructive')}
        >
          <UsageArc fraction={fraction} />
          {percent}%
        </Button>
      </TooltipTrigger>
      <TooltipContent side="top">
        {usage.usedLabel} of {usage.windowLabel} tokens
      </TooltipContent>
    </Tooltip>
  )
}

function SendCircle({ turn, hasDraft, onSend }: { turn: ComposerTurnState; hasDraft: boolean; onSend: () => void }) {
  const working = turn !== 'idle'
  return (
    <Button
      aria-label={working ? 'Stop the agent' : 'Send'}
      disabled={!working && !hasDraft}
      onClick={working ? undefined : onSend}
      className="size-12 rounded-full p-0"
    >
      {working ? <Square className="size-3.5 fill-current" /> : <ArrowUp className="size-5" />}
    </Button>
  )
}
