import { PencilRuler } from 'lucide-react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { Button } from '@/components/ui/button'
import { Tooltip, TooltipContent, TooltipHint, TooltipTrigger } from '@/components/ui/tooltip'
import type { ShortcutId } from '@/lib/shortcuts'

type InteractionModeToggleProps = {
  planning: boolean
  disabled?: boolean
  onPlanningChange: (planning: boolean) => void
  /** The binding itself lives in the screen that owns plan mode. */
  shortcut?: ShortcutId
}

/**
 * Plan mode: the agent plans before it acts. Always visible, so the mode can be found
 * without knowing a command (orca-screens.md, answer 6).
 */
export function InteractionModeToggle({ planning, disabled, onPlanningChange, shortcut }: InteractionModeToggleProps) {
  const label = planning ? 'Exit plan mode' : 'Plan first'
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        {/* Pressed is the ghost button's own state: the wash stays while plan mode is on. */}
        <Button
          disabled={disabled}
          variant="ghost"
          size="xs"
          aria-pressed={planning}
          onClick={() => onPlanningChange(!planning)}
        >
          <PencilRuler />
          <span>Plan</span>
        </Button>
      </TooltipTrigger>
      <TooltipContent side="top">
        {label}
        {shortcut ? (
          <TooltipHint>
            <ShortcutHint id={shortcut} />
          </TooltipHint>
        ) : null}
      </TooltipContent>
    </Tooltip>
  )
}
