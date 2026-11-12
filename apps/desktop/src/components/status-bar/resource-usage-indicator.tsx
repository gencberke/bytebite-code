import { Cpu } from 'lucide-react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import type { ResourceUsageView } from './status-bar-view'

type ResourceUsageIndicatorProps = {
  usage: ResourceUsageView
  onOpenSession: (sessionId: string) => void
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}

/** `CPU · memory` in the status bar; the popover breaks it down per session. */
export function ResourceUsageIndicator({ usage, onOpenSession, defaultOpen }: ResourceUsageIndicatorProps) {
  return (
    <Popover defaultOpen={defaultOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          aria-label={`Resource usage: CPU ${usage.cpuLabel}, memory ${usage.memoryLabel}`}
          className="inline-flex h-5 items-center gap-1 rounded-sm px-1 tabular-nums transition-colors hover:bg-sidebar-row-hover hover:text-sidebar-foreground outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50"
        >
          <Cpu className="size-3" aria-hidden="true" />
          <span>{usage.cpuLabel}</span>
          <span aria-hidden="true" className="opacity-50">
            ·
          </span>
          <span>{usage.memoryLabel}</span>
        </button>
      </PopoverTrigger>
      <PopoverContent side="top" align="start" sideOffset={6} className="w-80 p-0 text-xs" onFocusOutside={defaultOpen ? stayOpen : undefined}>
        <div className="flex items-baseline justify-between gap-3 border-b px-3 py-2">
          <span className="font-medium text-foreground">Resources</span>
          <span className="tabular-nums text-muted-foreground">
            CPU {usage.cpuLabel} · {usage.memoryLabel}
          </span>
        </div>
        {usage.sessions.length === 0 ? (
          <p className="px-3 py-3 text-muted-foreground">No session is running a provider process.</p>
        ) : (
          <ul className="flex flex-col py-1">
            {usage.sessions.map((session) => (
              <li key={session.id}>
                <button
                  type="button"
                  onClick={() => onOpenSession(session.id)}
                  className="flex w-full items-center gap-2 px-3 py-1.5 text-left transition-colors hover:bg-accent focus-visible:bg-accent focus-visible:outline-none"
                >
                  <ProviderMark provider={session.provider} />
                  <span className="min-w-0 flex-1 truncate text-foreground">{session.title}</span>
                  <span className="w-10 text-right tabular-nums text-muted-foreground">{session.cpuLabel}</span>
                  <span className="w-14 text-right tabular-nums text-muted-foreground">{session.memoryLabel}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </PopoverContent>
    </Popover>
  )
}

const stayOpen = (event: Event) => event.preventDefault()
