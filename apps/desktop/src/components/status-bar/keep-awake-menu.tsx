import { CoffeeIcon } from '@/components/ui/icons'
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
import { StatusBarIcon, useStatusMenuPlacement } from './status-bar'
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

/**
 * Keeps the computer from sleeping (orca-screens.md, answer 15), as a coffee cup in the status
 * bar after Capy. The cup brightens and carries a dot while the computer is kept awake; the
 * tooltip and the menu name the mode.
 */
export function KeepAwakeMenu({ keepAwake, onModeChange, defaultOpen }: KeepAwakeMenuProps) {
  const menu = useStatusMenuPlacement('end')
  const status = `${modeLabel[keepAwake.mode]} · ${keepAwake.active ? 'Active' : 'Inactive'}`
  return (
    <DropdownMenu modal={false} defaultOpen={defaultOpen}>
      <DropdownMenuTrigger asChild>
        <StatusBarIcon
          label={`Keep computer awake, ${status}`}
          tooltip="Keep computer awake"
          hint={status}
          className={cn(keepAwake.active && 'text-sidebar-foreground')}
        >
          <span className="relative flex">
            <CoffeeIcon />
            {keepAwake.active ? (
              <span
                aria-hidden="true"
                className="absolute -top-0.5 -right-0.5 size-1.5 rounded-full bg-sidebar-foreground"
              />
            ) : null}
          </span>
        </StatusBarIcon>
      </DropdownMenuTrigger>
      <DropdownMenuContent {...menu} className="w-72" onFocusOutside={defaultOpen ? stayOpen : undefined}>
        <DropdownMenuLabel className="flex items-center justify-between gap-3">
          <span className="whitespace-nowrap">Keep computer awake</span>
          <span className="font-normal whitespace-nowrap">{status}</span>
        </DropdownMenuLabel>
        <DropdownMenuSeparator />
        <DropdownMenuRadioGroup value={keepAwake.mode} onValueChange={(value) => onModeChange(value as KeepAwakeMode)}>
          {modes.map((mode) => (
            <DropdownMenuRadioItem key={mode.value} value={mode.value} className="py-1.5">
              <span className="flex flex-col">
                <span>{mode.label}</span>
                <span className="text-xs text-muted-foreground">{mode.description}</span>
              </span>
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

const stayOpen = (event: Event) => event.preventDefault()
