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
  /** Fixtures only: render open and stay open when focus moves, so several open states can sit on one page. */
  defaultOpen?: boolean
}

/** The permission policy for the next accepted message; active and queued work retain their choices. */
export function RuntimeModePicker({
  modes,
  modeId,
  disabled,
  effectiveLabel,
  onModeChange,
  defaultOpen
}: RuntimeModePickerProps) {
  const current = modes.find((mode) => mode.id === modeId) ?? modes[0]
  if (!current) return null
  const CurrentIcon = modeIcon[effectiveLabel ? 'ask' : current.icon]

  return (
    <DropdownMenu defaultOpen={defaultOpen} modal={false}>
      <DropdownMenuTrigger asChild>
        <Button
          disabled={disabled}
          variant="ghost"
          size="xs"
          title={
            effectiveLabel
              ? `Plan is active. ${current.label} is saved for execution after Plan.`
              : 'Applies to the next message. Active and queued messages keep their permissions.'
          }
          aria-label={`Permissions: ${effectiveLabel ?? current.label}`}
          className={cn('max-w-40', !effectiveLabel && current.warning && 'text-status-warning')}
        >
          <CurrentIcon />
          <span className="truncate">{effectiveLabel ?? current.label}</span>
        </Button>
      </DropdownMenuTrigger>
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
        <DropdownMenuRadioGroup value={current.id} onValueChange={onModeChange}>
          {modes.map((mode) => {
            const Icon = modeIcon[mode.icon]
            return (
              <DropdownMenuRadioItem key={mode.id} value={mode.id} className="items-start py-1.5">
                <Icon className={cn('mt-0.5', mode.warning && 'text-status-warning')} />
                <span className="flex min-w-0 flex-col gap-0.5">
                  <span className={cn(mode.warning && 'text-status-warning')}>{mode.label}</span>
                  <span className="text-xs text-muted-foreground">{mode.description}</span>
                </span>
              </DropdownMenuRadioItem>
            )
          })}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

const stayOpen = (event: Event) => event.preventDefault()
