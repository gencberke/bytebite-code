import { useEffect, useRef, useState } from 'react'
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
import { IconButton } from '@/components/ui/icon-button'
import { ArrowLeftIcon, ArrowRotateCwIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { ResourceIcon } from './extension-artwork'
import type { Marketplace, PluginListing } from './extension-view'
import { validDirectSelector } from './marketplace-selector'

type Review = { item: PluginListing; action: PluginListing['actions'][number] }
type Props = { markets: Marketplace[]; installed: boolean; close: () => void; refresh: () => void }

export function PluginMarketplace({ markets, installed, close, refresh }: Props) {
  const [marketId, choose] = useState<string>()
  const market = markets.find((candidate) => candidate.id === marketId)
  const [entries, show] = useState<PluginListing[]>()
  const [query, search] = useState('')
  const [page, limit] = useState(32)
  const [installedOnly, filter] = useState(installed)
  const [review, select] = useState<Review>()
  const [pending, wait] = useState(false)
  const [error, fail] = useState('')
  const [notice, notify] = useState('')
  const busy = useRef(false)
  const read = useRef<AbortController | null>(null)
  useEffect(() => () => read.current?.abort(), [])
  const results = useRef<HTMLDivElement>(null)
  const reset = () => {
    limit(32)
    results.current?.scrollTo(0, 0)
  }
  const load = async (target: Marketplace) => {
    if (busy.current) return
    busy.current = true
    wait(true)
    fail('')
    notify('')
    reset()
    if (marketId !== target.id) {
      search('')
      filter(installed)
    }
    choose(target.id)
    show(undefined)
    const controller = new AbortController()
    read.current = controller
    try {
      const items = await target.list(controller.signal)
      if (!controller.signal.aborted) show(items)
    } catch (e) {
      if (!controller.signal.aborted) fail(e instanceof Error ? e.message : String(e))
    } finally {
      read.current = null
      if (!controller.signal.aborted) wait(false)
      busy.current = false
    }
  }
  const apply = async () => {
    if (!review || busy.current) return
    busy.current = true
    wait(true)
    fail('')
    try {
      await review.action.run()
      notify(review.item.selector + ' · Request completed. Restart the harness to load changes.')
    } catch (e) {
      fail(e instanceof Error ? e.message : String(e))
    } finally {
      // Never offer to retry a command whose outcome may be uncertain.
      select(undefined)
      show(undefined)
      refresh()
      wait(false)
      busy.current = false
    }
  }
  const selector = query.trim()
  const needle = selector.toLowerCase()
  const matches = entries?.filter(
    (item) => installedOnly === item.installed && [item.selector, item.origin].join(' ').toLowerCase().includes(needle)
  )
  const direct = market?.direct
  const byName =
    direct &&
    market &&
    !installedOnly &&
    validDirectSelector(market, selector) &&
    !entries?.some((p) => p.selector === selector || (p.installed && selector.startsWith(p.selector + '@')))
  return (
    <Dialog
      open
      onOpenChange={(value) => {
        if (!value && !(review && busy.current)) close()
      }}
    >
      <DialogContent className="flex max-h-11/12 flex-col sm:max-w-2xl" showCloseButton={!review || !pending}>
        <DialogHeader>
          <DialogTitle>{review ? review.action.label + ' plugin?' : 'Plugin marketplaces'}</DialogTitle>
          <DialogDescription>
            {review
              ? 'Changes apply across this profile’s projects and CLI.'
              : 'Choose a profile to browse its plugins. Its CLI may contact the marketplace.'}
          </DialogDescription>
        </DialogHeader>
        {review && market ? (
          <>
            <div className="surface-inset space-y-3 p-4 text-row">
              <div className="flex items-center gap-2">
                <ProviderMark provider={market.provider} iconClassName="size-5" />
                {market.name}
              </div>
              <div className="space-y-1 break-all">
                <p className="font-medium">{review.item.selector}</p>
                <p className="text-muted-foreground">
                  {review.item.origin}
                  {review.item.version &&
                    (review.item.installed ? ' · Installed ' : ' · Listed ') + review.item.version}
                </p>
              </div>
            </div>
            <p className="text-row text-secondary-foreground">
              {review.action.label === 'Disable'
                ? 'Current sessions may keep access until the harness restarts.'
                : 'Only proceed if you trust this publisher. Plugins may run code, add hooks and tools, or read files. The harness resolves the final version and may enable it immediately.'}
            </p>
            <DialogFooter>
              <Button variant="outline" disabled={pending} onClick={() => select(undefined)}>
                <ArrowLeftIcon />
                Back
              </Button>
              <Button disabled={pending} onClick={() => void apply()}>
                {pending ? 'Working…' : 'Confirm ' + review.action.label.toLowerCase()}
              </Button>
            </DialogFooter>
          </>
        ) : (
          <>
            <div className="flex flex-wrap gap-2 overflow-y-auto">
              {markets.map((p) => (
                <Button
                  key={p.id}
                  variant={market?.id === p.id ? 'secondary' : 'outline'}
                  size="sm"
                  disabled={pending}
                  aria-pressed={market?.id === p.id}
                  aria-label={'Browse plugins for ' + p.name}
                  className="max-w-full rounded-full"
                  onClick={() => void load(p)}
                >
                  <ProviderMark provider={p.provider} iconClassName="size-4" />
                  <span className="truncate">{p.name}</span>
                </Button>
              ))}
            </div>
            {pending && (
              <p className="text-row text-muted-foreground" role="status">
                Reading plugins…
              </p>
            )}
            {notice && (
              <p className="text-row" role="status">
                {notice}
              </p>
            )}
            {error && (
              <p className="text-row text-destructive" role="alert">
                {error}
              </p>
            )}
            {market && !entries && !pending && (
              <Button variant="outline" className="self-start" onClick={() => void load(market)}>
                <ArrowRotateCwIcon />
                Refresh plugins
              </Button>
            )}
            {market && entries && matches && (
              <>
                <div className="flex flex-wrap items-center gap-2">
                  {[false, true].map((value) => (
                    <Button
                      key={String(value)}
                      size="sm"
                      className="rounded-full"
                      aria-pressed={installedOnly === value}
                      variant={installedOnly === value ? 'secondary' : 'ghost'}
                      onClick={() => {
                        filter(value)
                        reset()
                      }}
                    >
                      {value ? 'Installed' : 'Available'}
                    </Button>
                  ))}
                  <Input
                    type="search"
                    aria-label="Search plugins"
                    className="min-w-40 flex-1 rounded-full"
                    placeholder={!installedOnly && direct ? direct.example : 'Search plugins'}
                    value={query}
                    onChange={(e) => {
                      search(e.target.value)
                      reset()
                    }}
                  />
                  <IconButton label="Refresh plugins" onClick={() => void load(market)}>
                    <ArrowRotateCwIcon />
                  </IconButton>
                </div>
                {direct && !installedOnly && (
                  <div className="flex flex-wrap items-center justify-between gap-2 text-row text-muted-foreground">
                    <span>
                      {market.packages
                        ? 'Enter an npm package with its exact version.'
                        : 'Enter a plugin ID from the official or partner marketplace.'}
                    </span>
                    {byName && (
                      <Button
                        size="sm"
                        variant="outline"
                        onClick={() =>
                          select({
                            item: {
                              selector,
                              origin: market.packages ? 'npm registry' : selector.split('@')[1]!,
                              installed: false,
                              actions: []
                            },
                            action: { label: 'Install', run: () => direct.install(selector) }
                          })
                        }
                      >
                        Review install
                      </Button>
                    )}
                  </div>
                )}
                <div ref={results} className="min-h-0 overflow-y-auto text-row">
                  {!matches.length && !byName && (installedOnly || !direct) && (
                    <p className="py-6 text-center text-muted-foreground" role="status">
                      {installedOnly && !query ? 'No installed profile plugins' : 'No matching plugins'}
                    </p>
                  )}
                  {matches.slice(0, page).map((item, index) => (
                    <div key={item.selector + index} className="flex items-center gap-3 border-b py-3 last:border-b-0">
                      <ResourceIcon item={{ name: item.selector.split('@')[0] ?? item.selector, kind: 'Plugin' }} />
                      <div className="min-w-0 flex-1 space-y-1">
                        <p className="break-all font-medium">{item.selector}</p>
                        <p className="truncate text-muted-foreground">
                          {[item.version, item.origin].filter(Boolean).join(' · ')}
                        </p>
                      </div>
                      {item.actions.map((action) => (
                        <Button
                          variant="outline"
                          size="sm"
                          key={action.label}
                          aria-label={action.label + ' ' + item.selector}
                          onClick={() => select({ item, action })}
                        >
                          {action.label}
                        </Button>
                      ))}
                    </div>
                  ))}
                  {matches.length > page && (
                    <Button className="mt-2" variant="ghost" onClick={() => limit(page + 32)}>
                      Show more
                    </Button>
                  )}
                </div>
              </>
            )}
          </>
        )}
      </DialogContent>
    </Dialog>
  )
}
