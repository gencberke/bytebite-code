import { ArrowUp, CornerDownRight, ListEnd, Loader2, Square } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { modKeyLabel } from '@/lib/platform-keys'
import type { ComposerTurnState, SendMode } from './composer-view'

type SendButtonProps = {
  turn: ComposerTurnState
  hasDraft: boolean
  /** What Enter does now. */
  sendMode: SendMode
  /** What Mod+Enter does instead, when there is a choice. */
  alternateMode?: SendMode
  /** The modifier is held: the button names the alternate action. */
  modifierHeld: boolean
  disabledReason?: string
  onSend: (mode: SendMode) => void
  onStop: () => void
}

const modeLabel = {
  send: { label: 'Send', icon: ArrowUp },
  queue: { label: 'Queue', icon: ListEnd },
  steer: { label: 'Steer', icon: CornerDownRight }
} as const

/**
 * Send, Stop and Stopping share one slot, so the toolbar never shifts. A typed draft keeps
 * Send while a turn runs when sending is enabled; otherwise Stop remains available.
 */
export function SendButton({
  turn,
  hasDraft,
  sendMode,
  alternateMode,
  modifierHeld,
  disabledReason,
  onSend,
  onStop
}: SendButtonProps) {
  if (turn !== 'idle' && (!hasDraft || disabledReason !== undefined)) {
    const stopping = turn === 'stopping'
    return (
      <Button
        size="icon-sm"
        variant="secondary"
        className="rounded-full"
        disabled={stopping}
        aria-label={stopping ? 'Stopping…' : 'Stop the agent'}
        onClick={onStop}
      >
        {stopping ? (
          <Loader2 className="animate-spin motion-reduce:animate-none" />
        ) : (
          <Square className="size-3.5 fill-current" />
        )}
      </Button>
    )
  }

  const disabled = !hasDraft || disabledReason !== undefined
  const alternate = modifierHeld && alternateMode !== undefined && !disabled
  const mode = alternate ? alternateMode : sendMode
  const { label, icon: Icon } = modeLabel[mode]

  // Holding the modifier turns the button into a labelled pill, so the alternate is never a surprise.
  const button = alternate ? (
    <Button
      size="sm"
      className="h-8 rounded-full"
      onClick={() => onSend(mode)}
      onMouseDown={(event) => event.preventDefault()}
    >
      <Icon />
      {label}
    </Button>
  ) : (
    <Button
      size="icon-sm"
      className="rounded-full"
      aria-label={label}
      disabled={disabled}
      onClick={() => onSend(mode)}
      onMouseDown={(event) => event.preventDefault()}
    >
      <ArrowUp />
    </Button>
  )

  const hint =
    disabledReason ??
    (alternateMode && !alternate
      ? `${label} · ${modKeyLabel}↵ to ${modeLabel[alternateMode].label.toLowerCase()}`
      : undefined)
  if (!hint) return button

  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span className="inline-flex">{button}</span>
      </TooltipTrigger>
      <TooltipContent side="top" sideOffset={4}>
        {hint}
      </TooltipContent>
    </Tooltip>
  )
}
