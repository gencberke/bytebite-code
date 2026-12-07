// Fixture support for the status bar's pending variants B (GEN-44), kept out of the planned
// `ResourceUsageIndicator` and `KeepAwakeMenu`, which draw variant A: the resource popover with
// its states in the header and a shared runtime as a group, and Keep awake's refusal as a warning
// cup and a well in its menu.
import { useId, useState } from 'react'
import { CoffeeIcon, SpeedometerLatencySpeedIcon, WarningIcon } from '@/components/ui/icons'
import { ProviderMark } from '@/components/session-list/provider-mark'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import { keepAwakeFailedTitle, keepAwakeModes, keepAwakeRetryNote, keepAwakeStatus } from './keep-awake-menu'
import { ProviderUsageIndicator } from './provider-usage-indicator'
import { StatusBar, StatusBarIcon } from './status-bar'
import { providerUsage } from './status-bar-samples'
import type { KeepAwakeMode, KeepAwakeView, ResourceUsageView } from './status-bar-view'

const stayOpen = (event: Event) => event.preventDefault()

/** Variant B's status lines under the header: what this sample is missing or could not do. */
function statusLines(usage: ResourceUsageView) {
  if (usage.readError) return []
  return [
    usage.cpuLabel === undefined ? 'Measuring CPU…' : undefined,
    usage.unreadProcesses
      ? `Partial: ${usage.unreadProcesses === 1 ? '1 process' : `${usage.unreadProcesses} processes`} not read`
      : undefined,
    usage.windowExcluded ? "Not counting this window's own processes" : undefined
  ].filter((line): line is string => line !== undefined)
}

/**
 * Variant B of the resource popover: states as lines under the header, the CPU column absent
 * until it is measured, and a shared runtime as a group whose figures sit on its heading while
 * each of its Sessions opens from its own row.
 */
function ResourcePopoverB({ usage }: { usage: ResourceUsageView }) {
  const measured = usage.cpuLabel !== undefined
  const runtimes = usage.runtimes ?? []
  const lines = statusLines(usage)
  const figures = usage.readError
    ? undefined
    : measured
      ? `CPU ${usage.cpuLabel} · ${usage.memoryLabel}`
      : usage.memoryLabel
  return (
    <Popover defaultOpen>
      <PopoverTrigger asChild>
        <StatusBarIcon
          label={usage.readError ? 'Resource usage could not be read' : `Resource usage: ${figures}`}
          tooltip={usage.readError ? 'Resources · Could not read' : `Resources · ${figures}`}
        >
          <SpeedometerLatencySpeedIcon />
        </StatusBarIcon>
      </PopoverTrigger>
      <PopoverContent side="top" align="end" className="w-80 p-0 text-xs" onFocusOutside={stayOpen}>
        <div className="flex flex-col gap-0.5 px-3 pt-3 pb-1">
          <div className="flex items-baseline justify-between gap-3">
            <span className="font-medium text-muted-foreground">Resources</span>
            {figures ? <span className="text-muted-foreground tabular-nums">{figures}</span> : null}
          </div>
          {usage.readError ? (
            <p role="status" className="text-foreground">
              Could not read resource use. Trying again shortly. {usage.readError}
            </p>
          ) : (
            lines.map((line) => (
              <p key={line} className="text-muted-foreground">
                {line}
              </p>
            ))
          )}
        </div>
        {usage.readError ? (
          <div className="pb-2" />
        ) : (
          <ul className="flex flex-col p-1">
            {usage.sessions.map((session) => (
              <li key={session.id}>
                <RowButton variant="menu" className="text-xs">
                  <ProviderMark provider={session.provider} />
                  <span className="min-w-0 flex-1 truncate text-foreground">{session.title}</span>
                  {measured ? (
                    // A process first seen in this sample has no CPU yet; it reads as a dash, never empty.
                    <span className="w-10 text-right text-muted-foreground tabular-nums">
                      {session.cpuLabel ?? '—'}
                    </span>
                  ) : null}
                  <span className="w-14 text-right text-muted-foreground tabular-nums">{session.memoryLabel}</span>
                </RowButton>
              </li>
            ))}
            {runtimes.map((runtime) => (
              <li key={runtime.id} className="flex flex-col">
                <div className="flex min-h-control-sm items-center gap-2 px-2 text-muted-foreground">
                  <ProviderMark provider={runtime.provider} />
                  <span className="min-w-0 flex-1 truncate">
                    {runtime.provider.name} · shared by {runtime.sessions.length}
                  </span>
                  {measured ? <span className="w-10 text-right tabular-nums">{runtime.cpuLabel ?? '—'}</span> : null}
                  <span className="w-14 text-right tabular-nums">{runtime.memoryLabel}</span>
                </div>
                <ul className="flex flex-col">
                  {runtime.sessions.map((session) => (
                    <li key={session.id}>
                      <RowButton variant="menu" className="pl-8 text-xs">
                        <span className="min-w-0 flex-1 truncate text-foreground">{session.title}</span>
                      </RowButton>
                    </li>
                  ))}
                </ul>
              </li>
            ))}
          </ul>
        )}
      </PopoverContent>
    </Popover>
  )
}

/** The status bar with variant B of the resource popover open. */
export function ResourceVariantBDemo({ usage }: { usage: ResourceUsageView }) {
  return (
    <StatusBar onOpenSettings={() => undefined}>
      <ProviderUsageIndicator usage={providerUsage} onRefresh={() => undefined} />
      <ResourcePopoverB usage={usage} />
    </StatusBar>
  )
}

/**
 * Variant B of a refused Keep awake: the whole cup takes the warning tone instead of a dot (the
 * status in its name and tooltip reads Failed, so color is not the only sign), and the menu opens
 * with a well that says what failed and why.
 */
function KeepAwakeMenuB({ keepAwake, open }: { keepAwake: KeepAwakeView; open?: boolean }) {
  const [mode, setMode] = useState(keepAwake.mode)
  const view = { ...keepAwake, mode }
  const status = keepAwakeStatus(view)
  const reasonId = useId()
  return (
    <DropdownMenu modal={false} defaultOpen={open}>
      <DropdownMenuTrigger asChild>
        <StatusBarIcon
          label={`Keep computer awake, ${status}`}
          tooltip="Keep computer awake"
          hint={status}
          // The darker warning step keeps 3:1 on the light chrome; the tint stays while the menu is open.
          className={cn(
            view.failure &&
              'text-status-warning-text hover:text-status-warning-text data-[state=open]:text-status-warning-text'
          )}
        >
          <CoffeeIcon />
        </StatusBarIcon>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        side="top"
        align="end"
        className="w-72"
        aria-describedby={view.failure ? reasonId : undefined}
        onFocusOutside={open ? stayOpen : undefined}
      >
        <DropdownMenuLabel className="flex items-center justify-between gap-3">
          <span className="whitespace-nowrap">Keep computer awake</span>
          <span className="font-normal whitespace-nowrap">{status}</span>
        </DropdownMenuLabel>
        {view.failure ? (
          <div id={reasonId} role="status" className="mx-1 mb-1 flex gap-2 surface-inset p-2 text-xs">
            <WarningIcon aria-hidden="true" className="mt-0.5 size-3.5 shrink-0 text-status-warning-text" />
            <div className="flex min-w-0 flex-col gap-0.5">
              <p className="font-medium text-foreground">{keepAwakeFailedTitle}</p>
              <p className="text-muted-foreground">
                {view.failure} {keepAwakeRetryNote}
              </p>
            </div>
          </div>
        ) : null}
        <DropdownMenuSeparator />
        <DropdownMenuRadioGroup value={mode} onValueChange={(value) => setMode(value as KeepAwakeMode)}>
          {keepAwakeModes.map((entry) => (
            <DropdownMenuRadioItem key={entry.value} value={entry.value} className="py-1.5">
              <span className="flex flex-col">
                <span>{entry.label}</span>
                <span className="text-xs text-muted-foreground">{entry.description}</span>
              </span>
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

/** The status bar with variant B of a refused Keep awake, its menu open or closed. */
export function KeepAwakeVariantBDemo({ keepAwake, open }: { keepAwake: KeepAwakeView; open?: boolean }) {
  return (
    <StatusBar onOpenSettings={() => undefined}>
      <ProviderUsageIndicator usage={providerUsage} onRefresh={() => undefined} />
      <StatusBarIcon label="Resource usage" tooltip="Resources">
        <SpeedometerLatencySpeedIcon />
      </StatusBarIcon>
      <KeepAwakeMenuB keepAwake={keepAwake} open={open} />
    </StatusBar>
  )
}
