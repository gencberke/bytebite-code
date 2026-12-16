import { ArrowCurvedRightIcon, ArrowUpIcon, CheckLgIcon, FollowupIcon, StopIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { PendingIcon } from '@/components/ui/pending-icon'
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
  alternateDisabledReason?: string
  /** The disabled reason is a short wait: a drafted message shows progress in place of Send. */
  pending?: boolean
  onSend: (mode: SendMode) => void
  onStop: () => void
}

const modeLabel = {
  send: { label: 'Send', icon: ArrowUpIcon },
  queue: { label: 'Queue', icon: FollowupIcon },
  steer: { label: 'Steer', icon: ArrowCurvedRightIcon },
  save: { label: 'Save', icon: CheckLgIcon }
} as const

/**
 * Send, Stop and Stopping share one slot. Keyboard submission stays available
 * while a Turn works, and the button keeps Stop within reach.
 * It is the composer's one prominent action, so it is a step taller than the toolbar around it.
 */
export function SendButton({
  turn,
  hasDraft,
  sendMode,
  alternateMode,
  modifierHeld,
  disabledReason,
  alternateDisabledReason,
  pending,
  onSend,
  onStop
}: SendButtonProps) {
  const availableAlternateMode = alternateDisabledReason === undefined ? alternateMode : undefined
  if (turn !== 'idle') {
    const stopping = turn === 'stopping'
    const button = (
      <Button
        size="icon"
        className="size-control-lg rounded-full p-0"
        disabled={stopping}
        aria-label={stopping ? 'Stopping…' : 'Stop the agent'}
        onClick={onStop}
      >
        {stopping ? <PendingIcon /> : <StopIcon className="size-5" />}
      </Button>
    )
    if (stopping || !hasDraft) return button

    // Stop shows the reason for a blocked primary action and the shortcuts that can still send.
    return (
      <Tooltip>
        <TooltipTrigger asChild>{button}</TooltipTrigger>
        <TooltipContent side="top">
          {disabledReason ?? `Enter to ${modeLabel[sendMode].label.toLowerCase()}`}
          {availableAlternateMode
            ? ` · ${modKeyLabel}Enter to ${modeLabel[availableAlternateMode].label.toLowerCase()}`
            : ''}
        </TooltipContent>
      </Tooltip>
    )
  }

  const alternate = modifierHeld && alternateMode !== undefined
  const mode = alternate ? alternateMode : sendMode
  const reason = alternate ? alternateDisabledReason : disabledReason
  const disabled = !hasDraft || reason !== undefined
  const { label, icon: Icon } = modeLabel[mode]
  // Whether Enter or a click sent it, the waiting message is named in the slot itself.
  const waiting = pending && hasDraft && reason !== undefined

  const button = (
    <Button
      size="icon"
      aria-label={waiting ? reason : label}
      aria-busy={waiting || undefined}
      className="size-control-lg rounded-full p-0"
      disabled={disabled}
      onClick={() => onSend(mode)}
      onMouseDown={(event) => event.preventDefault()}
    >
      {waiting ? (
        <PendingIcon />
      ) : alternate || mode === 'save' ? (
        <Icon className="size-5" />
      ) : (
        <ArrowUpIcon className="size-5" />
      )}
    </Button>
  )

  const hint =
    reason ??
    (alternate
      ? label
      : availableAlternateMode
        ? `${label} · ${modKeyLabel}↵ to ${modeLabel[availableAlternateMode].label.toLowerCase()}`
        : undefined)
  if (!hint) return button

  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span className="inline-flex">{button}</span>
      </TooltipTrigger>
      <TooltipContent side="top">{hint}</TooltipContent>
    </Tooltip>
  )
}
