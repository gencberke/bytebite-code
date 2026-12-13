import type { ReactNode } from 'react'

/** Keep the tray mounted as requests arrive and leave so the queue keeps its pending actions. */
export function ComposerTray({ children }: { children: ReactNode }) {
  return (
    <div
      data-slot="composer-tray"
      className="mx-composer-tray -mb-composer-overlap flex max-h-composer-tray min-w-0 flex-col overflow-y-auto rounded-t-lg rounded-b-none surface-card pb-3 empty:hidden [&>*]:shrink-0 [&>*+*]:border-t [&>*+*]:border-border [&_[data-slot=request-card]]:rounded-none [&_[data-slot=request-card]]:border-0 [&_[data-slot=request-card]]:bg-transparent [&_[data-slot=request-card]:not(:focus-visible)]:shadow-none"
    >
      {children}
    </div>
  )
}
