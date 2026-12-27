import { useState } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Switch } from '@/components/ui/switch'
import { ResourceIcon } from './extension-artwork'
import type { NativeTarget } from './extension-view'
import { skillAccess, type SkillProduct } from './skill-products'

export function SkillDetail({
  product,
  targets,
  busy,
  miss,
  refresh
}: {
  product: SkillProduct
  targets: NativeTarget[]
  busy: boolean
  miss?: string
  refresh: () => void
}) {
  const [pending, wait] = useState(false)
  const [error, fail] = useState<{ harness: string; message: string }>()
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
  return (
    <div className="space-y-8">
      <header className="flex items-center gap-4">
        <ResourceIcon item={product} size="large" />
        <div className="min-w-0 space-y-1">
          <h1 className="text-title break-all">{product.name}</h1>
          <p className="text-muted-foreground">Skill</p>
        </div>
      </header>
      {miss && <p className="text-secondary-foreground">{miss}</p>}
      <section className="space-y-2">
        <h2 className="text-reading font-medium">Harnesses</h2>
        <p className="text-muted-foreground">
          Every harness uses the same folder, so an edit reaches all of them. Restart open sessions to load changes.
        </p>
        <div>
          {skillAccess(product, targets).map(({ harness, on, note, change }) => (
            <div key={harness.id} className="flex min-h-14 flex-wrap items-center gap-3 border-b py-2 last:border-b-0">
              <ProviderMark provider={harness.provider} iconClassName="size-5" />
              <span className="mr-auto flex min-w-0 flex-col">
                <span aria-hidden="true">{harness.name}</span>
                <span className="text-xs break-all text-muted-foreground">{note}</span>
              </span>
              <Switch
                checked={on}
                disabled={!change || pending || busy}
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
    </div>
  )
}
