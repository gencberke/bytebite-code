import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { ArrowRotateCwIcon, ArrowRightIcon, WarningIcon } from '@/components/ui/icons'
import { providerName } from './extension-access-demo'
import { ResourceIcon } from './extension-library-demo'
import { inventory, releases, type ExtensionSample } from './extension-samples'

export const available = inventory.filter((item) => item.update)
export function UpdatesDemo({
  review,
  updated,
  checked,
  check
}: {
  review: (item: ExtensionSample) => void
  updated: Set<string>
  checked: boolean
  check: () => void
}) {
  const pending = available.filter((item) => !updated.has(item.name))
  return (
    <div className="min-h-0 overflow-auto pb-8">
      <div className="mx-auto flex max-w-196 flex-col gap-6">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="space-y-1">
            <h2 className="text-title">Available updates</h2>
            <p role="status" className="text-xs text-muted-foreground">
              {checked ? 'Checked just now' : 'Checked 12 minutes ago · 1 source unavailable'}
            </p>
          </div>
          <Button variant="outline" size="sm" onClick={check}>
            <ArrowRotateCwIcon />
            Check for updates
          </Button>
        </div>
        <div className="surface-inset px-4">
          {pending.map(
            (item) =>
              item.update && (
                <div key={item.name} className="flex flex-wrap items-center gap-3 py-4">
                  <ResourceIcon item={item} />
                  <div className="min-w-0 flex-1 basis-48 space-y-1">
                    <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                      <h3 className="font-medium">{item.name}</h3>
                      <span className="flex items-center gap-1 text-xs text-muted-foreground">
                        {item.version} <ArrowRightIcon className="size-3.5" /> {item.update.next}
                      </span>
                    </div>
                    <p className="text-xs text-muted-foreground">
                      {item.kind} · {item.source} · {providerName(item.update.profile)}
                    </p>
                    {item === releases && (
                      <p className="flex items-center gap-1.5 pt-1 text-xs text-status-warning-text">
                        <WarningIcon className="size-3.5" />
                        New command on session start
                      </p>
                    )}
                  </div>
                  <Button variant="outline" size="sm" aria-label={'Review ' + item.name} onClick={() => review(item)}>
                    Review
                  </Button>
                </div>
              )
          )}
          {!pending.length && <p className="py-4 text-muted-foreground">No more updates to review.</p>}
        </div>
        {updated.size > 0 && (
          <div className="space-y-2">
            <h3 className="font-medium">Updated on disk</h3>
            {available.map(
              (item) =>
                updated.has(item.name) && (
                  <p key={item.name} role="status" className="text-row">
                    {item.name} {item.update?.next} ·{' '}
                    <span className="text-muted-foreground">
                      {item.kind === 'MCP server'
                        ? 'Reconnect to load the new server.'
                        : 'Open sessions keep ' + item.version + ' until reloaded.'}
                    </span>
                  </p>
                )
            )}
          </div>
        )}
        <div className="space-y-3">
          <h3 className="font-medium">Other sources</h3>
          {[
            ['Playwright', checked ? 'Up to date · 1.7.0' : 'Registry unavailable · Last checked 2 days ago'],
            ['Linear', 'Managed by the remote service'],
            ['Local Skills', '3 local copies without an update source']
          ].map(([name, note]) => (
            <div key={name} className="flex flex-wrap items-baseline gap-x-4 gap-y-1 text-row">
              <span className="w-32">{name}</span>
              <span className="text-muted-foreground">{note}</span>
            </div>
          ))}
        </div>
      </div>
    </div>
  )
}

export function ReviewUpdateDemo({
  item,
  close,
  apply
}: {
  item: ExtensionSample
  close: () => void
  apply: () => void
}) {
  if (!item.update) return null
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close()
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>
            Update {item.name} to {item.update.next}?
          </DialogTitle>
          <DialogDescription>
            {item.source} · {item.kind} · Installed {item.version}
          </DialogDescription>
        </DialogHeader>
        <div className="space-y-4 text-row">
          <div className="surface-inset space-y-2 p-3">
            {item === releases && (
              <p className="flex items-center gap-2 font-medium text-status-warning-text">
                <WarningIcon className="size-4" />
                New session hook
              </p>
            )}
            <p>{item.update.change}</p>
            {item === releases && (
              <code className="block text-xs break-all text-secondary-foreground">node ./hooks/session-start.mjs</code>
            )}
          </div>
          <div className="space-y-1">
            <h3 className="font-medium">Where this takes effect</h3>
            <p className="text-muted-foreground">{item.update.effect} This includes the CLI.</p>
          </div>
        </div>
        <DialogFooter>
          <DialogClose asChild>
            <Button variant="outline">Cancel</Button>
          </DialogClose>
          <Button onClick={apply}>{item === releases ? 'Allow hook and update' : 'Update'}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
