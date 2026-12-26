import type { SessionTabView } from '@/components/session-tabs/session-tab-strip'
import { ProviderMark } from '@/components/session-list/provider-mark'

export function MobileSessionTitle({ tab }: { tab?: SessionTabView }) {
  return (
    <div className="flex min-w-0 flex-1 items-center gap-2 px-2">
      {tab?.provider?.mark && (
        <ProviderMark provider={tab.provider} className="size-4 shrink-0 items-center justify-center" />
      )}
      <h2 className="truncate text-title">{tab?.title}</h2>
    </div>
  )
}
