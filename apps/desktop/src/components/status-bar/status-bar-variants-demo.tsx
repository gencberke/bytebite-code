// Fixture support for the status bar's pending variant B of the resource popover (GEN-44), kept
// out of the planned `ResourceUsageIndicator`, which draws variant A: its states in the header and
// a shared runtime as a group.
import { SpeedometerLatencySpeedIcon } from '@/components/ui/icons'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { RowButton } from '@/components/ui/row-button'
import { ProviderUsageIndicator } from './provider-usage-indicator'
import { StatusBar, StatusBarIcon } from './status-bar'
import { providerUsage } from './status-bar-samples'
import type { ResourceUsageView } from './status-bar-view'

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
