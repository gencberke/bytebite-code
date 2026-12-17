import { ArrowRotateCwIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { PendingIcon } from '@/components/ui/pending-icon'
import type { AppUpdateView } from './status-bar-view'

export function AppUpdateRow({ app, providerBusy }: { app: AppUpdateView; providerBusy: boolean }) {
  const busy = app.phase === 'checking' || app.phase === 'installing'
  const status = {
    idle: '',
    checking: 'Checking for app updates…',
    available: `Version ${app.latest} available`,
    current: 'No newer app version on this channel.',
    failed: app.error,
    installing: 'Downloading and verifying before restart…'
  }[app.phase]
  return (
    <div className="flex flex-col gap-2 border-b border-border px-3 pt-1.5 pb-2">
      <div className="flex items-center gap-2">
        <span className="font-medium">ByteBite Code</span>
        <span className="text-muted-foreground tabular-nums">{app.version}</span>
        <IconButton
          className="-mr-1.5 ml-auto"
          size="xs"
          label="Check for app updates"
          disabled={busy}
          onClick={app.refresh}
        >
          {busy ? <PendingIcon /> : <ArrowRotateCwIcon />}
        </IconButton>
      </div>
      <p role="status" className="text-muted-foreground empty:hidden">
        {status}
      </p>
      {app.phase === 'available' && (
        <Button size="sm" disabled={providerBusy} onClick={app.install}>
          Update &amp; restart
        </Button>
      )}
    </div>
  )
}
