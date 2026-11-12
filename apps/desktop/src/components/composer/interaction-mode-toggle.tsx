import { PencilRuler } from 'lucide-react'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { Button } from '@/components/ui/button'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import type { ShortcutId } from '@/lib/shortcuts'

type InteractionModeToggleProps = {
  planning: boolean
  onPlanningChange: (planning: boolean) => void
  /** The binding itself lives in the screen that owns plan mode. */
  shortcut?: ShortcutId
}

/**
 * Plan mode: the agent plans before it acts. Always visible, so the mode can be found
 * without knowing a command (orca-screens.md, answer 6).
 */
export function InteractionModeToggle({ planning, onPlanningChange, shortcut }: InteractionModeToggleProps) {
  const label = planning ? 'Exit plan mode' : 'Plan first'
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          variant={planning ? 'secondary' : 'ghost'}
          size="xs"
          aria-pressed={planning}
          onClick={() => onPlanningChange(!planning)}
          className={planning ? 'text-secondary-foreground' : undefined}
        >
          <PencilRuler />
          Plan
        </Button>
      </TooltipTrigger>
      <TooltipContent side="top" sideOffset={4}>
        {label}
        {shortcut ? <ShortcutHint id={shortcut} className="ml-2" /> : null}
      </TooltipContent>
    </Tooltip>
  )
}
