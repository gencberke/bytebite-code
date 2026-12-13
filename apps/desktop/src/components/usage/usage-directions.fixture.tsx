// GEN-299 · Pending. Compare the same two accounts and model limit at the status bar.
import { useRef, useState } from 'react'
import { SessionScreen, settledTurns } from '@/components/app-shell/session-screen-demo'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { StatusBar, StatusBarIcon } from '@/components/status-bar/status-bar'
import { StatusBarDemo } from '@/components/status-bar/status-bar-demo'
import { providerUsage } from '@/components/status-bar/status-bar-samples'
import { IconButton } from '@/components/ui/icon-button'
import { ArrowRotateCwIcon, BarChartIcon, ChevronRightMdIcon } from '@/components/ui/icons'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { RowButton } from '@/components/ui/row-button'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { defineFixture } from '@/fixtures/define-fixture'
import { cn } from '@/lib/class-names'
import type { ProviderUsageView, UsageWindowView } from './usage-limits-view'
import { closestLimit, percent, refreshLimitsLabel } from './usage-limits-wording'

function Provider({ entry }: { entry: ProviderUsageView }) {
  return (
    <span className="flex items-center gap-2 text-row font-medium">
      <span aria-hidden="true">
        <ProviderMark provider={entry.provider} />
      </span>
      {entry.provider.name}
      <span className="text-xs font-normal text-muted-foreground">{entry.plan}</span>
    </span>
  )
}

function Details({ window, entry }: { window: UsageWindowView; entry?: ProviderUsageView }) {
  return (
    <>
      {window.meters.map((meter) => (
        <div key={meter.label ?? window.label} className="flex h-control-sm items-center gap-2">
          <span className="flex-1">
            {!entry && meter.label ? <span className="text-muted-foreground">{window.label} · </span> : null}
            {meter.label ?? (entry ? <Provider entry={entry} /> : window.label)}
          </span>
          <span className="font-medium tabular-nums">{percent(meter.left)}%</span>
          <span className="w-16 text-right text-muted-foreground tabular-nums">{meter.resetLabel}</span>
        </div>
      ))}
    </>
  )
}

function ColumnLabels({ label }: { label: string }) {
  return (
    <div className="flex items-center gap-2 text-muted-foreground">
      <span className="flex-1">{label}</span>
      <span>Left</span>
      <span className="w-16 text-right">Refills in</span>
    </div>
  )
}

function OverviewRow({ entry }: { entry: ProviderUsageView }) {
  const [expanded, setExpanded] = useState(false)
  return (
    <>
      <RowButton aria-expanded={expanded} onClick={() => setExpanded(!expanded)} className="h-control-lg px-2">
        <ChevronRightMdIcon
          aria-hidden="true"
          className={cn('size-3.5 text-muted-foreground', expanded && 'rotate-90')}
        />
        <span className="flex-1">
          <Provider entry={entry} />
        </span>
        {entry.windows.map((window) => (
          <span key={window.label} className="w-14 text-right text-sm font-medium tabular-nums">
            <span className="sr-only">{window.label} remaining </span>
            {percent(window.left)}%
          </span>
        ))}
      </RowButton>
      {expanded ? (
        <div className="mx-2 my-1 rounded-md bg-inset px-3 py-2">
          <ColumnLabels label="Limit" />
          {entry.windows.map((window) => (
            <Details key={window.label} window={window} />
          ))}
        </div>
      ) : null}
    </>
  )
}

function Overview() {
  return (
    <div className="px-1 pt-2 pb-1">
      <div className="flex items-center gap-2 px-2 pb-1 text-muted-foreground">
        <span className="flex-1">Remaining</span>
        <span className="w-14 text-right">Session</span>
        <span className="w-14 text-right">Weekly</span>
      </div>
      {providerUsage.providers.map((entry) => (
        <OverviewRow entry={entry} key={entry.provider.name} />
      ))}
    </div>
  )
}

function Accounts() {
  const [period, setPeriod] = useState('Session')
  return (
    <div className="flex flex-col gap-3 px-3 pt-1 pb-2">
      <ToggleGroup
        type="single"
        aria-label="Limit window"
        value={period}
        onValueChange={(next) => {
          if (next) setPeriod(next)
        }}
        className="w-full"
      >
        {['Session', 'Weekly'].map((label) => (
          <ToggleGroupItem key={label} className="flex-1" value={label}>
            {label}
          </ToggleGroupItem>
        ))}
      </ToggleGroup>
      <ColumnLabels label="Provider" />
      {providerUsage.providers.map((entry) => {
        const window = entry.windows.find((candidate) => candidate.label === period)
        if (!window) return null
        const grouped = window.meters.length > 1
        return (
          <section key={entry.provider.name}>
            {grouped && <Provider entry={entry} />}
            <div className={cn(grouped && 'mt-1 pl-6')}>
              <Details window={window} entry={entry} />
            </div>
          </section>
        )
      })}
    </div>
  )
}

function BalanceBar({ left }: { left: number }) {
  return (
    <span aria-hidden="true" className="block h-1.5 w-full overflow-hidden rounded-full bg-foreground/10">
      <span className="block h-full rounded-full bg-foreground/75" style={{ width: `${percent(left)}%` }} />
    </span>
  )
}

function LowestBalance({ entry }: { entry: ProviderUsageView }) {
  const [open, setOpen] = useState(false)
  const limit = entry.windows
    .flatMap((window) => window.meters.map((meter) => ({ window, meter })))
    .sort((a, b) => a.meter.left - b.meter.left)[0]
  if (!limit) return null
  const { window, meter } = limit
  return (
    <section className="py-1">
      <RowButton aria-expanded={open} onClick={() => setOpen(!open)} className="flex-col items-stretch gap-2 px-3 py-3">
        <span className="flex items-center gap-2">
          <Provider entry={entry} />
          <span className="ml-auto text-row font-medium tabular-nums">{percent(meter.left)}% left</span>
          <ChevronRightMdIcon aria-hidden="true" className={cn('size-4 text-muted-foreground', open && 'rotate-90')} />
        </span>
        {!open && (
          <>
            <BalanceBar left={meter.left} />
            <span className="flex justify-between text-muted-foreground">
              <span>{[window.label, meter.label].filter(Boolean).join(' · ')}</span>
              {meter.resetLabel && <span>Refills in {meter.resetLabel}</span>}
            </span>
          </>
        )}
      </RowButton>
      {open && (
        <div className="flex flex-col gap-4 px-3 pb-3">
          {entry.windows.map((w) => (
            <section key={w.label} className="flex flex-col gap-2">
              <h3 className="flex justify-between font-medium">
                {w.label}
                <span className="font-normal text-muted-foreground">Refills in</span>
              </h3>
              {w.meters.map((m) => (
                <div key={m.label ?? w.label} className="flex items-center gap-3 tabular-nums">
                  <span className="w-16 shrink-0">{m.label ?? 'All models'}</span>
                  <BalanceBar left={m.left} />
                  <span className="w-8 shrink-0 text-right font-medium">
                    {percent(m.left)}%<span className="sr-only"> left</span>
                  </span>
                  <span className="w-14 shrink-0 text-right text-muted-foreground">{m.resetLabel ?? '—'}</span>
                </div>
              ))}
            </section>
          ))}
        </div>
      )}
    </section>
  )
}
function UsagePreview({ variant }: { variant: 'accounts' | 'overview' | 'lowest' }) {
  const content = useRef<HTMLDivElement>(null)
  const [updated, setUpdated] = useState(providerUsage.updatedLabel)
  return (
    <StatusBar onOpenSettings={() => undefined}>
      <Popover defaultOpen>
        <PopoverTrigger asChild>
          <StatusBarIcon label="Usage" hint={closestLimit(providerUsage)?.hint}>
            <BarChartIcon />
          </StatusBarIcon>
        </PopoverTrigger>
        <PopoverContent
          side="top"
          align="end"
          aria-label="Usage limits"
          className="max-h-(--radix-popover-content-available-height) w-84 overflow-y-auto p-0 text-xs"
          ref={content}
          tabIndex={-1}
          onOpenAutoFocus={(event) => {
            event.preventDefault()
            content.current?.focus()
          }}
          onFocusOutside={(event) => event.preventDefault()}
        >
          <div className="flex h-control-lg items-center gap-2 pr-1.5 pl-3">
            <span className="text-row font-medium">{variant === 'lowest' ? 'Lowest remaining' : 'Usage limits'}</span>
            <span className="ml-auto text-muted-foreground">{updated}</span>
            <IconButton
              label={refreshLimitsLabel}
              size="xs"
              side="right"
              onClick={() => setUpdated('Updated just now')}
            >
              <ArrowRotateCwIcon />
            </IconButton>
          </div>
          {variant === 'lowest' ? (
            <div className="mx-1 divide-y border-t">
              {providerUsage.providers.map((entry) => (
                <LowestBalance key={entry.provider.name} entry={entry} />
              ))}
            </div>
          ) : variant === 'accounts' ? (
            <Accounts />
          ) : (
            <Overview />
          )}
        </PopoverContent>
      </Popover>
    </StatusBar>
  )
}

function usageScreen(variant: 'current' | 'overview' | 'accounts' | 'lowest') {
  return defineFixture({
    render: () => (
      <SessionScreen
        sidebar={<ProjectViewSample />}
        timeline={settledTurns}
        composer={{}}
        statusPreview={variant === 'current' ? <StatusBarDemo usageOpen /> : <UsagePreview variant={variant} />}
      />
    )
  })
}

export const current = usageScreen('current')
export const overview = usageScreen('overview')
export const accounts = usageScreen('accounts')

export const lowest = usageScreen('lowest')
