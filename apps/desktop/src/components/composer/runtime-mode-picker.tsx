import { EditPencilIcon, ExclamationMarkCircleIcon, HandRaisedIcon, ShieldCheckIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'
import type { RuntimeModeView } from './composer-view'

const modeIcon = {
  ask: HandRaisedIcon,
  edits: EditPencilIcon,
  auto: ShieldCheckIcon,
  full: ExclamationMarkCircleIcon
} as const

type RuntimeModePickerProps = {
  modes: RuntimeModeView[]
  modeId: string
  disabled?: boolean
  /** Plan, saved on the Session, overrides the retained execution choice until a permission is chosen. */
  effectiveLabel?: string
  onModeChange: (id: string) => void
  /**
   * Shows only the mode's glyph; its name is the accessible name and the tooltip, and the menu
   * still lists every mode with its description, as the card composer shows it (GEN-290). The
   * earlier composer shows the label.
   */
  iconOnly?: boolean
  /** Fixtures only: render open and stay open when focus moves, so several open states can sit on one page. */
  defaultOpen?: boolean
}

/**
 * The permission policy for the next accepted message; active and queued work retain their choices.
 * A provider with one mode (OpenCode, D-76) shows it the same way, and its menu describes that mode
 * without offering a choice.
 */
export function RuntimeModePicker({
  modes,
  modeId,
  disabled,
  effectiveLabel,
  onModeChange,
  iconOnly = false,
  defaultOpen
}: RuntimeModePickerProps) {
  const current = modes.find((mode) => mode.id === modeId) ?? modes[0]
  if (!current) return null
  const CurrentIcon = modeIcon[effectiveLabel ? 'ask' : current.icon]
  const label = effectiveLabel ?? current.label
  const only = modes.length === 1 && !effectiveLabel
  const note = effectiveLabel
    ? `Plan is active. ${current.label} is saved for execution after Plan.`
    : 'Applies to the next message. Active and queued messages keep their permissions.'

  const trigger = (
    <DropdownMenuTrigger asChild>
      <Button
        disabled={disabled}
        variant="ghost"
        size="xs"
        // The icon-only trigger names the mode in its tooltip instead.
        title={iconOnly ? undefined : note}
        aria-label={`Permissions: ${label}`}
        // Marks a mode that grants more access, for a track that sets its chips' color itself.
        data-warning={(!effectiveLabel && current.warning) || undefined}
        className={cn('max-w-40', !effectiveLabel && current.warning && 'text-status-warning')}
      >
        <CurrentIcon />
        {iconOnly ? null : <span className="truncate">{label}</span>}
      </Button>
    </DropdownMenuTrigger>
  )

  return (
    <DropdownMenu defaultOpen={defaultOpen} modal={false}>
      {iconOnly ? (
        <Tooltip>
          <TooltipTrigger asChild>{trigger}</TooltipTrigger>
          <TooltipContent side="top">{label}</TooltipContent>
        </Tooltip>
      ) : (
        trigger
      )}
      <DropdownMenuContent
        side="top"
        align="start"
        className="w-72"
        onFocusOutside={defaultOpen ? stayOpen : undefined}
      >
        {effectiveLabel && (
          <DropdownMenuLabel className="whitespace-normal">
            Plan is active. {current.label} is saved for execution. Choose a permission mode to leave Plan.
          </DropdownMenuLabel>
        )}
        {only ? (
          // Nothing to choose: the one mode as its row reads, with no check and no action.
          <div className="menu-item items-start py-1.5">
            <ModeRow mode={current} />
          </div>
        ) : (
          <DropdownMenuRadioGroup value={current.id} onValueChange={onModeChange}>
            {modes.map((mode) => (
              <DropdownMenuRadioItem key={mode.id} value={mode.id} className="items-start py-1.5">
                <ModeRow mode={mode} />
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

function ModeRow({ mode }: { mode: RuntimeModeView }) {
  const Icon = modeIcon[mode.icon]
  return (
    <>
      <Icon className={cn('mt-0.5', mode.warning && 'text-status-warning')} />
      <span className="flex min-w-0 flex-col gap-0.5">
        <span className={cn(mode.warning && 'text-status-warning')}>{mode.label}</span>
        <span className="text-xs text-muted-foreground">{mode.description}</span>
      </span>
    </>
  )
}

const stayOpen = (event: Event) => event.preventDefault()
