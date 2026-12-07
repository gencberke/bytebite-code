import { useId } from 'react'
import { CoffeeIcon, WarningIcon } from '@/components/ui/icons'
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
import { StatusBarIcon } from './status-bar'
import type { KeepAwakeMode, KeepAwakeView } from './status-bar-view'

/** The three modes with their approved descriptions. */
export const keepAwakeModes: { value: KeepAwakeMode; label: string; description: string }[] = [
  { value: 'on', label: 'On', description: 'Keep this computer awake continuously' },
  { value: 'agent', label: 'Agent', description: 'Stay awake while an agent is working' },
  { value: 'off', label: 'Off', description: 'Allow normal system sleep behavior' }
]

const modeLabel = Object.fromEntries(keepAwakeModes.map((mode) => [mode.value, mode.label])) as Record<
  KeepAwakeMode,
  string
>

type KeepAwakeMenuProps = {
  keepAwake: KeepAwakeView
  onModeChange: (mode: KeepAwakeMode) => void
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}

/** The mode and whether it holds now: "Agent · Active", or "Agent · Failed" when the system refused. */
export function keepAwakeStatus(keepAwake: KeepAwakeView) {
  const state = keepAwake.failure ? 'Failed' : keepAwake.active ? 'Active' : 'Inactive'
  return `${modeLabel[keepAwake.mode]} · ${state}`
}

/** GEN-44, variant A: what a refused assertion means, and when it is tried again. */
export const keepAwakeFailedTitle = 'Could not keep this computer awake'
export const keepAwakeRetryNote = 'ByteBite Code tries again when the mode or the running work changes.'

/**
 * Keeps the computer from sleeping (orca-screens.md, answer 15), as a coffee cup in the status
 * bar after Capy. The cup brightens and carries a dot while the computer is kept awake; the
 * tooltip and the menu name the mode. When the system refuses (GEN-44, variant A, the owner's
 * choice of 2026-12-08), a small warning mark takes the dot's place (a shape of its own, not only
 * a color, as the failed provider update has), the status reads Failed and the menu says why
 * under its header; the menu names that reason as its description.
 */
export function KeepAwakeMenu({ keepAwake, onModeChange, defaultOpen }: KeepAwakeMenuProps) {
  const status = keepAwakeStatus(keepAwake)
  const failed = keepAwake.failure !== undefined
  const reasonId = useId()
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
            {failed ? (
              <WarningIcon
                aria-hidden="true"
                className="absolute -top-1 -right-1 size-2.5 rounded-xs bg-sidebar text-status-warning-text"
              />
            ) : keepAwake.active ? (
              <span
                aria-hidden="true"
                className="absolute -top-0.5 -right-0.5 size-1.5 rounded-full bg-sidebar-foreground"
              />
            ) : null}
          </span>
        </StatusBarIcon>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        side="top"
        align="end"
        className="w-72"
        aria-describedby={failed ? reasonId : undefined}
        onFocusOutside={defaultOpen ? stayOpen : undefined}
      >
        <DropdownMenuLabel className="flex items-center justify-between gap-3">
          <span className="whitespace-nowrap">Keep computer awake</span>
          <span className={cn('font-normal whitespace-nowrap', failed && 'text-status-warning-text')}>{status}</span>
        </DropdownMenuLabel>
        {failed ? (
          <div id={reasonId} role="status" className="flex flex-col gap-0.5 px-2 pb-1.5 text-xs">
            <p className="text-foreground">{keepAwakeFailedTitle}</p>
            <p className="text-muted-foreground">
              {keepAwake.failure} {keepAwakeRetryNote}
            </p>
          </div>
        ) : null}
        <DropdownMenuSeparator />
        <DropdownMenuRadioGroup value={keepAwake.mode} onValueChange={(value) => onModeChange(value as KeepAwakeMode)}>
          {keepAwakeModes.map((mode) => (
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
