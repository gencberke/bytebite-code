import { Coffee } from 'lucide-react'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { cn } from '@/lib/class-names'
import type { KeepAwakeMode, KeepAwakeView } from './status-bar-view'

const modes: { value: KeepAwakeMode; label: string; description: string }[] = [
  { value: 'on', label: 'On', description: 'Keep this computer awake continuously' },
  { value: 'agent', label: 'Agent', description: 'Stay awake while an agent is working' },
  { value: 'off', label: 'Off', description: 'Allow normal system sleep behavior' }
]

const modeLabel = Object.fromEntries(modes.map((mode) => [mode.value, mode.label])) as Record<KeepAwakeMode, string>

type KeepAwakeMenuProps = {
  keepAwake: KeepAwakeView
  onModeChange: (mode: KeepAwakeMode) => void
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}

/** Keeps the computer from sleeping, after Orca's status bar segment (orca-screens.md, answer 15). */
export function KeepAwakeMenu({ keepAwake, onModeChange, defaultOpen }: KeepAwakeMenuProps) {
  const status = `${modeLabel[keepAwake.mode]} · ${keepAwake.active ? 'Active' : 'Inactive'}`
  return (
    <DropdownMenu modal={false} defaultOpen={defaultOpen}>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          aria-label={`Keep computer awake, ${status}`}
          title={`Keep computer awake: ${status}`}
          className="inline-flex h-5 items-center gap-1 rounded-sm px-1 transition-colors hover:bg-sidebar-row-hover hover:text-sidebar-foreground outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50"
        >
          <Coffee className={cn('size-3', keepAwake.active && 'text-sidebar-foreground')} aria-hidden="true" />
          <span className="font-medium">{modeLabel[keepAwake.mode]}</span>
          <span aria-hidden="true" className={cn('size-1.5 rounded-full', keepAwake.active ? 'bg-sidebar-foreground' : 'bg-sidebar-secondary-foreground/40')} />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent side="top" align="end" sideOffset={6} className="w-72" onFocusOutside={defaultOpen ? stayOpen : undefined}>
        <DropdownMenuLabel className="flex items-center justify-between gap-3">
          <span className="whitespace-nowrap">Keep computer awake</span>
          <span className="whitespace-nowrap font-normal text-muted-foreground">{status}</span>
        </DropdownMenuLabel>
        <DropdownMenuSeparator />
        <DropdownMenuRadioGroup value={keepAwake.mode} onValueChange={(value) => onModeChange(value as KeepAwakeMode)}>
          {modes.map((mode) => (
            <DropdownMenuRadioItem key={mode.value} value={mode.value} className="py-1.5">
              <span className="flex flex-col">
                <span>{mode.label}</span>
                <span className="text-2xs text-muted-foreground">{mode.description}</span>
              </span>
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

const stayOpen = (event: Event) => event.preventDefault()
