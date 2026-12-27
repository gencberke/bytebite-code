import { useState } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { ChevronRightMdIcon, PlusIcon, ShieldCheckIcon } from '@/components/ui/icons'
import { RowButton } from '@/components/ui/row-button'
import { Switch } from '@/components/ui/switch'
import { ResourceIcon } from './extension-artwork'
import type { InstalledExtension, NativeTarget } from './extension-view'
import { harnessNames, inUse, serverInput, type ServerProduct } from './server-products'
import { ServerSignIn, SignInError, type ServerSignIns } from './server-sign-in'

function HarnessRow({
  product,
  target,
  item,
  busy,
  signIns,
  change,
  remove,
  open
}: {
  product: ServerProduct
  target: NativeTarget
  item?: InstalledExtension
  busy: boolean
  signIns: ServerSignIns
  change: (run: () => Promise<void>) => Promise<void>
  remove: () => void
  open: (item: InstalledExtension) => void
}) {
  const [pending, wait] = useState(false)
  const [error, fail] = useState('')
  const on = !!item && inUse(item)
  const input = serverInput(product)
  const only = product.defaults.length + product.projects.length === 1
  // A harness without an off setting drops the entry. Keep that to entries that can be added again.
  const removes = on && !item.setEnabled && !!item.remove && !!item.origin
  const next = on
    ? item.setEnabled
      ? () => item.setEnabled!(false)
      : removes
        ? item.remove
        : undefined
    : item?.setEnabled
      ? () => item.setEnabled!(true)
      : !item && input && target.add
        ? () => target.add!(input)
        : undefined
  const run = async () => {
    if (!next || pending) return
    if (removes && only) return remove()
    wait(true)
    fail('')
    try {
      await change(next)
    } catch (e) {
      fail(e instanceof Error ? e.message : String(e))
    }
    wait(false)
  }
  const name = harnessNames(target)
  return (
    <div className="flex min-h-14 flex-wrap items-center gap-3 border-b py-2 last:border-b-0">
      <span className="flex -space-x-1">
        {target.harnesses.map((p) => (
          <ProviderMark key={p.id} provider={p.provider} iconClassName="size-5" />
        ))}
      </span>
      <span className="mr-auto flex min-w-0 flex-col">
        <span aria-hidden="true">{name}</span>
        <span className="text-xs break-all text-muted-foreground">
          {!next
            ? 'Manage in ' + name
            : removes
              ? 'Turning this off removes it from ' + name
              : item
                ? target.source
                : 'Not added'}
        </span>
      </span>
      {on && item.endpoint && product.listing?.signIn !== false && (
        <ServerSignIn item={item} name={product.name} signIns={signIns} />
      )}
      {item && (
        <Button
          variant="ghost"
          size="sm"
          className="text-muted-foreground"
          aria-label={'Configuration in ' + name}
          onClick={() => open(item)}
        >
          Configuration
        </Button>
      )}
      <Switch
        checked={on}
        disabled={!next || pending || busy}
        aria-label={'Use ' + product.name + ' in ' + name}
        onCheckedChange={() => void run()}
      />
      {error && (
        <p role="alert" className="basis-full text-destructive">
          {error}
        </p>
      )}
      {on && <SignInError item={item} signIns={signIns} />}
    </div>
  )
}

export function ServerDetail({
  product,
  targets,
  busy,
  signIns,
  refresh,
  open,
  addToProject,
  removed
}: {
  product: ServerProduct
  /** Profile configurations that accept a new server. */
  targets: NativeTarget[]
  busy: boolean
  signIns: ServerSignIns
  refresh: () => void
  open: (item: InstalledExtension) => void
  addToProject?: () => void
  removed: () => void
}) {
  const [removing, ask] = useState(false)
  const [pending, wait] = useState(false)
  const [error, fail] = useState('')
  const declared = [...product.defaults, ...product.projects]
  const removable = declared.filter((item) => item.remove)
  const rows = [
    ...product.defaults.map((item) => ({ target: item.target, item })),
    ...targets
      .filter((target) => !product.defaults.some((item) => item.target.id === target.id))
      .map((target) => ({ target, item: undefined }))
  ].sort((a, b) => harnessNames(a.target).localeCompare(harnessNames(b.target)))
  const change = async (run: () => Promise<void>) => {
    try {
      await run()
    } finally {
      refresh()
    }
  }
  const removeAll = async () => {
    wait(true)
    fail('')
    try {
      for (const item of removable) await item.remove!()
      removed()
    } catch (e) {
      fail(e instanceof Error ? e.message : String(e))
      wait(false)
      refresh()
    }
  }
  return (
    <div className="space-y-8">
      <header className="flex flex-wrap items-center gap-4">
        <ResourceIcon item={product} size="large" />
        <div className="min-w-0 flex-1 basis-60 space-y-1">
          <h1 className="text-title break-all">{product.name}</h1>
          {product.listing && <p>{product.listing.description}</p>}
          <p className="flex items-center gap-1 text-muted-foreground">
            {product.listing && <ShieldCheckIcon className="size-3.5 shrink-0" />}
            {product.listing ? 'Verified address' : 'MCP server · Not verified'}
          </p>
        </div>
        {removable.length > 0 && (
          <Button variant="outline" size="sm" disabled={busy} onClick={() => ask(true)}>
            Remove…
          </Button>
        )}
      </header>
      <section className="space-y-2">
        <h2 className="text-reading font-medium">Harnesses</h2>
        <p className="text-muted-foreground">
          Used in all projects, unless a project has its own setting. Restart open sessions to load changes.
        </p>
        <div>
          {rows.map(({ target, item }) => (
            <HarnessRow
              key={item?.id ?? target.id}
              product={product}
              target={target}
              item={item}
              busy={busy}
              signIns={signIns}
              change={change}
              remove={() => ask(true)}
              open={open}
            />
          ))}
        </div>
      </section>
      {(product.projects.length > 0 || addToProject) && (
        <section className="space-y-2">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="text-reading font-medium">Projects</h2>
            {addToProject && (
              <Button variant="ghost" size="sm" disabled={busy} onClick={addToProject}>
                <PlusIcon />
                Add to a project
              </Button>
            )}
          </div>
          {!product.projects.length && <p className="text-muted-foreground">No project adds this server itself.</p>}
          {product.projects.map((item) => (
            <div key={item.id} className="border-b last:border-b-0">
              <RowButton
                variant="quiet"
                className="min-h-14 gap-3"
                aria-label={'Configure ' + product.name + ' in ' + item.target.project!.name}
                onClick={() => open(item)}
              >
                <span className="mr-auto flex min-w-0 flex-col">
                  <span className="truncate">{item.target.project!.name}</span>
                  <span className="truncate text-xs text-muted-foreground">
                    {harnessNames(item.target)} · {inUse(item) ? 'On' : item.target.approval ? 'Blocked' : 'Off'}
                  </span>
                </span>
                <ChevronRightMdIcon className="size-4 text-muted-foreground" />
              </RowButton>
            </div>
          ))}
        </section>
      )}
      {removing && (
        <Dialog open onOpenChange={(value) => !value && !pending && ask(false)}>
          <DialogContent showCloseButton={!pending}>
            <DialogHeader>
              <DialogTitle>Remove {product.name}?</DialogTitle>
              <DialogDescription>
                Deletes its entry, including any headers saved with it, from the places below. Your account with the
                service is not affected.
              </DialogDescription>
            </DialogHeader>
            <ul className="surface-inset space-y-2 p-3 text-row">
              {removable.map(({ id, target }) => (
                <li key={id} className="flex flex-wrap justify-between gap-x-4">
                  <span>{(target.project ? target.project.name + ' · ' : '') + harnessNames(target)}</span>
                  <span className="font-mono break-all text-muted-foreground">{target.source}</span>
                </li>
              ))}
            </ul>
            {removable.length < declared.length && (
              <p className="text-row text-muted-foreground">Other entries must be removed in their harness.</p>
            )}
            {error && (
              <p role="alert" className="text-row text-destructive">
                {error}
              </p>
            )}
            <DialogFooter>
              <Button variant="outline" disabled={pending} onClick={() => ask(false)}>
                Cancel
              </Button>
              <Button variant="destructive" disabled={pending || busy} onClick={() => void removeAll()}>
                {pending ? 'Removing…' : 'Remove'}
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      )}
    </div>
  )
}
