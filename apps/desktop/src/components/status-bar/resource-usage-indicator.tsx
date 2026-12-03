import { SpeedometerLatencySpeedIcon } from '@/components/ui/icons'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { RowButton } from '@/components/ui/row-button'
import { StatusBarIcon, useStatusMenuPlacement } from './status-bar'
import type { ResourceUsageView } from './status-bar-view'

type ResourceUsageIndicatorProps = {
  usage: ResourceUsageView
  onOpenSession: (sessionId: string) => void
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}

/** A CPU icon in the status bar; its tooltip reads `CPU · memory`, the popover breaks it down per session. */
export function ResourceUsageIndicator({ usage, onOpenSession, defaultOpen }: ResourceUsageIndicatorProps) {
  const menu = useStatusMenuPlacement('end')
  return (
    <Popover defaultOpen={defaultOpen}>
      <PopoverTrigger asChild>
        <StatusBarIcon
          label={`Resource usage: CPU ${usage.cpuLabel}, memory ${usage.memoryLabel}`}
          tooltip={`Resources · CPU ${usage.cpuLabel} · ${usage.memoryLabel}`}
        >
          <SpeedometerLatencySpeedIcon />
        </StatusBarIcon>
      </PopoverTrigger>
      <PopoverContent
        {...menu}
        className="w-80 p-0 text-xs"
        onFocusOutside={defaultOpen ? stayOpen : undefined}
      >
        <div className="flex items-baseline justify-between gap-3 px-3 pt-3 pb-1">
          <span className="font-medium text-muted-foreground">Resources</span>
          <span className="text-muted-foreground tabular-nums">
            CPU {usage.cpuLabel} · {usage.memoryLabel}
          </span>
        </div>
        {usage.sessions.length === 0 ? (
          <p className="px-3 pt-1 pb-3 text-muted-foreground">No session is running a provider process.</p>
        ) : (
          <ul className="flex flex-col p-1">
            {usage.sessions.map((session) => (
              <li key={session.id}>
                <RowButton variant="menu" onClick={() => onOpenSession(session.id)} className="text-xs">
                  <ProviderMark provider={session.provider} />
                  <span className="min-w-0 flex-1 truncate text-foreground">{session.title}</span>
                  <span className="w-10 text-right text-muted-foreground tabular-nums">{session.cpuLabel}</span>
                  <span className="w-14 text-right text-muted-foreground tabular-nums">{session.memoryLabel}</span>
                </RowButton>
              </li>
            ))}
          </ul>
        )}
      </PopoverContent>
    </Popover>
  )
}

const stayOpen = (event: Event) => event.preventDefault()
