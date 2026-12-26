import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { ArrowRightIcon, ArrowRotateCwIcon } from '@/components/ui/icons'
import { ResourceIcon } from './extension-artwork'
import type { LocalLibrary } from './extension-view'

export function ExtensionUpdates({ library, refresh }: { library: LocalLibrary; refresh: () => void }) {
  const [review, setReview] = useState<string>()
  const remote = library.items.filter((item) => item.service).map((i) => i.name)
  const skills = library.items.filter((item) => item.kind === 'Skill').length
  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 className="font-medium text-reading">Local marketplaces</h2>
        <Button variant="outline" size="sm" onClick={refresh}>
          <ArrowRotateCwIcon /> Check local versions
        </Button>
      </div>
      {library.partial && (
        <p role="status" className="text-muted-foreground">
          Some local sources could not be checked.
        </p>
      )}
      {!library.versions.length && (
        <p role="status" className="text-muted-foreground">
          No matching versions in local marketplaces and the plugin cache.
        </p>
      )}
      {library.versions.map((version) => (
        <div key={version.id} className="space-y-3 border-b pb-4">
          <div className="flex flex-wrap items-center gap-3">
            <ResourceIcon item={{ name: version.name, kind: 'Plugin' }} />
            <div className="min-w-0 flex-1 basis-48 space-y-1">
              <div className="flex flex-wrap items-center gap-3">
                <h3 className="font-medium break-all">{version.name}</h3>
                <span className="inline-flex items-center gap-2 text-muted-foreground tabular-nums">
                  {version.cached}{' '}
                  {version.newer && (
                    <>
                      <ArrowRightIcon className="size-3.5" />
                      {version.offered}
                    </>
                  )}
                </span>
              </div>
              <p className="text-muted-foreground">{version.scope}</p>
            </div>
            <Button
              variant="outline"
              size="sm"
              aria-expanded={review === version.id}
              onClick={() => setReview(review === version.id ? undefined : version.id)}
            >
              {review === version.id ? 'Close' : 'Review'}
            </Button>
          </div>
          {review === version.id && (
            <div className="surface-inset space-y-2 p-4">
              <p>
                Cached copy {version.cached} · Local marketplace {version.offered}
              </p>
              <p className="font-mono break-all text-muted-foreground">.agents/plugins/marketplace.json</p>
              <p>
                Only the manifest versions were compared. Check local changes, hooks and tool access in the source
                before reinstalling through the harness.
              </p>
            </div>
          )}
        </div>
      ))}
      {(remote.length > 0 || skills > 0) && (
        <section className="space-y-3">
          <h2 className="font-medium text-reading">Other sources</h2>
          {remote.length > 0 && (
            <p className="text-muted-foreground">Updated by the service · {[...new Set(remote)].join(', ')}</p>
          )}
          {skills > 0 && (
            <p className="text-muted-foreground">Local Skills · {skills} without a verified update source</p>
          )}
        </section>
      )}
      <p className="text-xs text-muted-foreground">
        Local files only. Online marketplaces and running sessions were not checked.
      </p>
    </div>
  )
}
