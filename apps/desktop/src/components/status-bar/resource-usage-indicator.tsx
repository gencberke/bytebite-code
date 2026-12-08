import { useEffect, useState } from 'react'
import { SpeedometerLatencySpeedIcon } from '@/components/ui/icons'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { RowButton } from '@/components/ui/row-button'
import { StatusBarIcon } from './status-bar'
import type { ResourceUsageView } from './status-bar-view'

type ResourceUsageIndicatorProps = {
  /** Undefined until the first sample of a watch arrives. */
  usage: ResourceUsageView | undefined
  onOpenSession: (sessionId: string) => void
  /** Held while the tooltip or the popover shows, so the app measures only meanwhile; returns the release. */
  onWatch?: () => () => void
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}

/** CPU before a second reading exists: never 0% (GEN-44). */
const notMeasured = '—'

/** The readout's figures for its icon: `CPU · memory`, or that the read failed. */
function summary(usage: ResourceUsageView | undefined) {
  if (!usage) return { label: 'Resource usage', tooltip: 'Resources' }
  if (usage.readError) return { label: 'Resource usage could not be read', tooltip: 'Resources · Could not read' }
  if (usage.cpuLabel === undefined)
    return {
      label: `Resource usage: memory ${usage.memoryLabel}, CPU not measured yet`,
      tooltip: `Resources · ${usage.memoryLabel}`
    }
  return {
    label: `Resource usage: CPU ${usage.cpuLabel}, memory ${usage.memoryLabel}`,
    tooltip: `Resources · CPU ${usage.cpuLabel} · ${usage.memoryLabel}`
  }
}

/** A row's two figures; a missing CPU reads as a dash with its reason for assistive technology. */
function Figures({ cpuLabel, memoryLabel }: { cpuLabel?: string; memoryLabel: string }) {
  return (
    <>
      <span className="w-10 text-right text-muted-foreground tabular-nums">
        {cpuLabel ?? (
          <>
            <span aria-hidden="true">{notMeasured}</span>
            <span className="sr-only">CPU not measured yet</span>
          </>
        )}
      </span>
      <span className="w-14 text-right text-muted-foreground tabular-nums">{memoryLabel}</span>
    </>
  )
}

/**
 * The quiet lines under the rows (pending, GEN-44, variant A): the first sample, a partial read
 * and the window's own processes left out of the total.
 */
function notes(usage: ResourceUsageView | undefined) {
  if (!usage || usage.readError) return []
  return [
    usage.cpuLabel === undefined ? 'CPU shows after the next reading.' : undefined,
    usage.unreadProcesses
      ? `${usage.unreadProcesses === 1 ? '1 process' : `${usage.unreadProcesses} processes`} could not be read, so these figures may be low.`
      : undefined,
    usage.windowExcluded ? "This window's own processes are not counted." : undefined
  ].filter((note): note is string => note !== undefined)
}

/**
 * A CPU icon in the status bar; its tooltip reads `CPU · memory`, the popover breaks it down per
 * session (GEN-44, variant A, the owner's choice of 2026-12-08): CPU waits for a second reading as
 * a dash, a runtime several Sessions share is one row naming them that opens nothing, a partial
 * read and an uncounted window are quiet notes under the rows, and a failed read replaces the rows
 * with its reason. Choosing a Session's row opens it and closes the popover.
 */
export function ResourceUsageIndicator({ usage, onOpenSession, onWatch, defaultOpen }: ResourceUsageIndicatorProps) {
  const [open, setOpen] = useState(defaultOpen ?? false)
  const [tooltipOpen, setTooltipOpen] = useState(false)
  const showing = open || tooltipOpen
  useEffect(() => (showing ? onWatch?.() : undefined), [showing, onWatch])
  const { label, tooltip } = summary(usage)
  const runtimes = usage?.runtimes ?? []
  const footer = notes(usage)
  const choose = (sessionId: string) => {
    setOpen(false)
    onOpenSession(sessionId)
  }
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <StatusBarIcon label={label} tooltip={tooltip} onTooltipOpenChange={setTooltipOpen}>
          <SpeedometerLatencySpeedIcon />
        </StatusBarIcon>
      </PopoverTrigger>
      <PopoverContent
        side="top"
        align="end"
        className="w-80 p-0 text-xs"
        onFocusOutside={defaultOpen ? stayOpen : undefined}
      >
        <div className="flex items-baseline justify-between gap-3 px-3 pt-3 pb-1">
          <span className="font-medium text-muted-foreground">Resources</span>
          {!usage || usage.readError ? null : (
            // The first sample names only what it has; the note below says when CPU follows.
            <span className="text-muted-foreground tabular-nums">
              {usage.cpuLabel === undefined ? usage.memoryLabel : `CPU ${usage.cpuLabel} · ${usage.memoryLabel}`}
            </span>
          )}
        </div>
        {!usage ? (
          <div className="pb-2" />
        ) : usage.readError ? (
          <div role="status" className="flex flex-col gap-0.5 px-3 pt-1 pb-3">
            <p className="text-foreground">Could not read resource use. Trying again shortly.</p>
            <p className="text-muted-foreground">{usage.readError}</p>
          </div>
        ) : usage.sessions.length === 0 && runtimes.length === 0 ? (
          <p className="px-3 pt-1 pb-3 text-muted-foreground">No session is running a provider process.</p>
        ) : (
          <ul className="flex flex-col p-1">
            {usage.sessions.map((session) => (
              <li key={session.id}>
                <RowButton variant="menu" onClick={() => choose(session.id)} className="text-xs">
                  <ProviderMark provider={session.provider} />
                  <span className="min-w-0 flex-1 truncate text-foreground">{session.title}</span>
                  <Figures cpuLabel={session.cpuLabel} memoryLabel={session.memoryLabel} />
                </RowButton>
              </li>
            ))}
            {runtimes.map((runtime) => (
              <li key={runtime.id} className="flex items-start gap-2 rounded-md px-2 py-1.5">
                <ProviderMark provider={runtime.provider} className="mt-0.5" />
                <span className="flex min-w-0 flex-1 flex-col">
                  <span className="truncate text-foreground">{runtime.provider.name} runtime</span>
                  <span className="truncate text-muted-foreground">
                    {runtime.sessions.map((session) => session.title).join(', ')}
                  </span>
                </span>
                <Figures cpuLabel={runtime.cpuLabel} memoryLabel={runtime.memoryLabel} />
              </li>
            ))}
          </ul>
        )}
        {footer.length ? (
          <div className="flex flex-col gap-1 px-3 pb-3 text-muted-foreground">
            {footer.map((note) => (
              <p key={note}>{note}</p>
            ))}
          </div>
        ) : null}
      </PopoverContent>
    </Popover>
  )
}

const stayOpen = (event: Event) => event.preventDefault()
