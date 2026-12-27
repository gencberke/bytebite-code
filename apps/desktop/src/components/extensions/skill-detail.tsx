import { useId, useState } from 'react'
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
import { Switch } from '@/components/ui/switch'
import { ResourceIcon } from './extension-artwork'
import type { NativeTarget } from './extension-view'
import { skillAccess, skillPlace, type SkillProduct } from './skill-products'

export function SkillDetail({
  product,
  targets,
  namesake,
  busy,
  miss,
  refresh,
  removed
}: {
  product: SkillProduct
  targets: NativeTarget[]
  /** Another listed Skill has this name. */
  namesake: boolean
  busy: boolean
  miss?: string
  refresh: () => void
  removed: () => void
}) {
  const notes = useId()
  const [pending, wait] = useState(false)
  const [error, fail] = useState<{ harness: string; message: string }>()
  const [removing, ask] = useState(false)
  const run = async (harness: string, change: () => Promise<void>) => {
    if (pending) return
    wait(true)
    fail(undefined)
    try {
      await change()
    } catch (e) {
      fail({ harness, message: e instanceof Error ? e.message : String(e) })
    }
    wait(false)
    refresh()
  }
  const stored = product.entries.find((item) => item.remove)
  const used = product.entries.some((item) => item.target.harnesses.length)
  const remove = async () => {
    if (!stored || pending) return
    wait(true)
    fail(undefined)
    try {
      await stored.remove!()
      removed()
    } catch (e) {
      fail({ harness: '', message: e instanceof Error ? e.message : String(e) })
      refresh()
    }
    wait(false)
  }
  return (
    <div className="space-y-8">
      <header className="flex flex-wrap items-center gap-4">
        <ResourceIcon item={product} size="large" />
        <div className="min-w-0 flex-1 basis-60 space-y-1">
          <h1 className="text-title break-all">{product.name}</h1>
          <p className="text-muted-foreground">Skill · {skillPlace(product)}</p>
        </div>
        {stored && (!used || stored.skill?.unlink) && (
          <Button variant="outline" size="sm" disabled={pending || busy} onClick={() => ask(true)}>
            Remove from library…
          </Button>
        )}
        {stored && used && !stored.skill?.unlink && (
          <p className="text-muted-foreground">Turn it off in every harness to remove it.</p>
        )}
      </header>
      {miss && <p className="text-secondary-foreground">{miss}</p>}
      <section className="space-y-2">
        <h2 className="text-reading font-medium">Harnesses</h2>
        <p className="text-muted-foreground">
          Every harness uses the same folder, so an edit reaches all of them. Restart open sessions to load changes.
        </p>
        <div>
          {skillAccess(product, targets, namesake).map(({ harness, on, note, change }) => (
            <div key={harness.id} className="flex min-h-14 flex-wrap items-center gap-3 border-b py-2 last:border-b-0">
              <ProviderMark provider={harness.provider} iconClassName="size-5" />
              <span className="mr-auto flex min-w-0 flex-col">
                <span aria-hidden="true">{harness.name}</span>
                <span id={notes + harness.id} className="text-xs break-words text-muted-foreground">
                  {note}
                </span>
              </span>
              <Switch
                checked={on}
                disabled={!change || pending || busy}
                aria-describedby={notes + harness.id}
                aria-label={'Use ' + product.name + ' in ' + harness.name}
                onCheckedChange={() => change && void run(harness.id, change)}
              />
              {error?.harness === harness.id && (
                <p role="alert" className="basis-full text-destructive">
                  {error.message}
                </p>
              )}
            </div>
          ))}
        </div>
      </section>
      {removing && (
        <Dialog open onOpenChange={(value) => !value && !pending && ask(false)}>
          <DialogContent showCloseButton={!pending}>
            <DialogHeader>
              <DialogTitle>Remove {product.name} from the library?</DialogTitle>
              <DialogDescription>
                {stored?.skill?.unlink
                  ? 'Your folder stays where it is, and harnesses that use it keep it.'
                  : 'Deletes the downloaded copy, including any edits you made to it.'}
              </DialogDescription>
            </DialogHeader>
            {error?.harness === '' && (
              <p role="alert" className="text-row text-destructive">
                {error.message}
              </p>
            )}
            <DialogFooter>
              <Button variant="outline" disabled={pending} onClick={() => ask(false)}>
                Cancel
              </Button>
              <Button variant="destructive" disabled={pending || busy} onClick={() => void remove()}>
                {pending ? 'Removing…' : 'Remove'}
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      )}
    </div>
  )
}
