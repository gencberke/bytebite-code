import type { SessionTabView } from '@/components/session-tabs/session-tab-strip'
import { ComputerMark, connectionLabel, useSessionComputer } from '@/components/remote/session-computer'
import { ProviderMark } from '@/components/session-list/provider-mark'

export function MobileSessionTitle({ tab, project }: { tab?: SessionTabView; project?: string }) {
  const computer = useSessionComputer()
  const detail = computer && (connectionLabel[computer.connection] ?? project)
  return (
    <div className="flex min-w-0 flex-1 items-center gap-2 px-2">
      {tab?.provider?.mark && (
        <ProviderMark provider={tab.provider} className="size-4 shrink-0 items-center justify-center" />
      )}
      <div className="flex min-w-0 flex-col">
        <h2 className="truncate text-row font-medium">{tab?.title ?? 'New session'}</h2>
        {computer && (
          <span className="flex min-w-0 items-center gap-1 text-xs text-muted-foreground">
            <ComputerMark computer={computer} />
            <span className="truncate">
              <bdi>{computer.name}</bdi>
              {detail && ` · ${detail}`}
            </span>
          </span>
        )}
      </div>
    </div>
  )
}
