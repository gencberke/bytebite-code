import { ChevronDown, FilePenLine, Hand, ShieldAlert, ShieldCheck } from 'lucide-react'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { cn } from '@/lib/class-names'
import type { RuntimeModeView } from './composer-view'

const modeIcon = {
  ask: Hand,
  edits: FilePenLine,
  auto: ShieldCheck,
  full: ShieldAlert
} as const

type RuntimeModePickerProps = {
  modes: RuntimeModeView[]
  modeId: string
  onModeChange: (id: string) => void
  /** Fixtures only: render open and stay open when focus moves, so several open states can sit on one page. */
  defaultOpen?: boolean
}

/** The permission policy for the agent's next actions. It can change while a turn runs. */
export function RuntimeModePicker({ modes, modeId, onModeChange, defaultOpen }: RuntimeModePickerProps) {
  const current = modes.find((mode) => mode.id === modeId) ?? modes[0]
  if (!current) return null
  const CurrentIcon = modeIcon[current.icon]

  return (
    <DropdownMenu defaultOpen={defaultOpen} modal={false}>
      <DropdownMenuTrigger asChild>
        <Button
          variant="ghost"
          size="xs"
          aria-label={`Permissions: ${current.label}`}
          className={cn('max-w-40', current.warning && 'text-status-warning')}
        >
          <CurrentIcon />
          <span className="truncate">{current.label}</span>
          <ChevronDown />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        side="top"
        align="start"
        className="w-72"
        onFocusOutside={defaultOpen ? stayOpen : undefined}
      >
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
