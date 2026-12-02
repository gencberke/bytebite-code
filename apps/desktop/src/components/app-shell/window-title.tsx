// Design (GEN-246, proposal 6, accepted; drawn here for the pending floating layout, GEN-289).
import { ProviderMark } from '@/components/session-list/provider-mark'
import type { ProviderView } from '@/components/session-list/session-list-view'

/**
 * With one Session open, the window bar names it: its provider's mark and its title, in the
 * middle of the bar. The tab strip takes this place once a second Session is open.
 */
export function WindowTitle({ title, provider }: { title: string; provider?: ProviderView }) {
  return (
    <div
      data-tauri-drag-region
      data-slot="window-title"
      className="flex min-w-0 items-center gap-2 px-2 text-row font-medium text-sidebar-foreground"
    >
      {provider ? (
        <ProviderMark
          provider={provider}
          className="size-4 items-center justify-center text-sidebar-secondary-foreground"
        />
      ) : null}
      <span className="truncate">{title}</span>
    </div>
  )
}
