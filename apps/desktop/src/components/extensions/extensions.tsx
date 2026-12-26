import { useEffect, useImperativeHandle, useLayoutEffect, useRef, useState, type RefObject } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ArrowLeftIcon, ArrowRotateCwIcon, PlusIcon } from '@/components/ui/icons'
import { Switch } from '@/components/ui/switch'
import { cn } from '@/lib/class-names'
import { PluginMarketplace } from './plugin-marketplace'
import { ExtensionUpdates } from './extension-updates'
import { ExtensionAssignments } from './extension-assignments'
import { ResourceIcon } from './extension-artwork'
import { Directory, type Collection } from './extension-directory'
import { ExtensionEdit, targetName, type Edit } from './extension-edit'
import {
  allExtensions,
  InstalledList,
  LibraryFilters,
  LibraryHeader,
  type ExtensionRow,
  type LibraryOption,
  type LibraryFilter
} from './extension-library'
import type { InstalledExtension, LocalLibrary } from './extension-view'
import { serverCollections, serverDirectory, type ServerListing } from './server-directory'

function Selection({
  item,
  filter,
  lastRule,
  miss,
  change,
  extra
}: {
  item: InstalledExtension
  filter: LibraryFilter
  lastRule?: string
  miss?: string
  change: (edit: Edit) => void
  extra?: ServerListing
}) {
  const { target } = item
  const assignments = item.assignments?.() ?? []
  const skill = item.kind === 'Skill'
  const scoped = item.target.approval ? item.target.project?.id : skill ? filter.harness : filter.project
  const focused = assignments.find(({ target }) =>
    scoped
      ? skill
        ? target.harnesses.some((p) => p.id === scoped)
        : target.project?.id === scoped
      : target.id === lastRule
  )
  const remaining = scoped ? [] : assignments.filter((rule) => rule !== focused)
  return (
    <div className="space-y-8">
      <div className="flex items-center gap-4">
        <ResourceIcon item={item} size="large" />
        <div className="min-w-0 space-y-1">
          <h1 className="text-title break-all">{item.name}</h1>
          <p className="text-muted-foreground">{[item.kind, item.version].filter(Boolean).join(' · ')}</p>
        </div>
      </div>
      {focused ? (
        <ExtensionAssignments item={item} assignments={[focused]} change={change} focused miss={miss} />
      ) : miss ? (
        <p className="text-secondary-foreground">{miss}</p>
      ) : null}
      <section className="space-y-3">
        <h2 className="text-reading font-medium">Configuration</h2>
        <div className="surface-inset space-y-3 p-4">
          <div className="flex flex-wrap items-center gap-3">
            {target.harnesses.map((p) => (
              <span key={p.id} className="inline-flex items-center gap-2">
                <ProviderMark provider={p.provider} iconClassName="size-5" />
                <span aria-hidden>{p.name}</span>
              </span>
            ))}
            <span className="ml-auto text-secondary-foreground">{target.project?.name ?? 'Profile defaults'}</span>
          </div>
          <p className="font-mono break-all text-muted-foreground">
            {item.kind === 'Skill' ? target.source + '/' + item.name + '/SKILL.md' : target.source}
          </p>
        </div>
        {item.name !== item.nativeName && (
          <p className="text-muted-foreground break-all">Server ID · {item.nativeName}</p>
        )}
        {item.enabled !== undefined && (
          <div className="flex items-center justify-between gap-3 py-2">
            <span>{target.project ? 'Enabled in this project' : 'Enabled by default'}</span>
            {item.setEnabled ? (
              <Switch
                aria-label={'Enable ' + item.name}
                checked={item.enabled}
                onCheckedChange={(enabled) => change({ item, enabled })}
              />
            ) : (
              <span>{item.enabled ? 'On' : 'Off'}</span>
            )}
          </div>
        )}
        {!focused && (!skill || !remaining.length) && (
          <p className="text-muted-foreground">
            {skill
              ? 'The harness decides which Skills are available in each session.'
              : target.project
                ? 'This project file can be shared. Trust and profile settings affect what loads.'
                : 'Projects use this setting unless their configuration overrides it.'}
          </p>
        )}
        {extra && (
          <Button size="sm" variant="outline" onClick={() => change({ server: extra })}>
            <PlusIcon />
            Add to another configuration
          </Button>
        )}
        {!item.setEnabled && !focused && !remaining.length && (
          <p className="text-muted-foreground">Manage this source in the harness.</p>
        )}
      </section>
      {remaining.length > 0 && <ExtensionAssignments item={item} assignments={remaining} change={change} />}
    </div>
  )
}

function inScope(item: InstalledExtension, filter: LibraryFilter) {
  const { target } = item
  return (
    (!filter.kind || item.kind === filter.kind) &&
    (!filter.harness || target.harnesses.some((p) => p.id === filter.harness)) &&
    (!filter.project || !target.project || target.project.id === filter.project) &&
    [item.name, item.kind, target.source, targetName(target)]
      .join(' ')
      .toLowerCase()
      .includes(filter.query.trim().toLowerCase())
  )
}

type Props = {
  library?: LocalLibrary
  opening?: LibraryFilter & { noMatch?: boolean }
  projects: LibraryOption[]
  harnesses: LibraryOption[]
  loading: boolean
  error: boolean
  refresh: () => void
  onBack: RefObject<(() => boolean) | null>
  onClose: () => void
}

export function Extensions({ opening, library, projects, harnesses, loading, error, refresh, onBack, onClose }: Props) {
  const [section, go] = useState<'Installed' | 'Discover' | 'Updates'>(opening ? 'Installed' : 'Discover')
  const [filter, change] = useState(opening ?? allExtensions)
  const [search, type] = useState('')
  const [collection, browse] = useState<Collection<ServerListing>>()
  const [detail, select] = useState<{ id: string; lastRule?: string }>()
  const [edit, review] = useState<Edit>()
  const [notice, notify] = useState('')
  const [market, openMarket] = useState(false)
  const list = useRef<HTMLDivElement>(null)
  const last = useRef<HTMLElement | null>(null)
  const heading = useRef<HTMLButtonElement>(null)
  const items = library?.items ?? []
  const targets = library?.targets.filter((t) => t.add) ?? []
  const updates = section === 'Updates'
  const count = library?.versions.filter((v) => v.newer).length ?? 0
  const showing = section === 'Installed' || (!updates && !targets.length)
  const selected = items.find((i) => i.id === detail?.id)
  const activeEdit: Edit | undefined = (() => {
    if (!edit) return undefined
    if (!('item' in edit)) return edit
    const item = items.find((candidate) => candidate.id === edit.item.id)
    if (!item) return undefined
    if ('rule' in edit) {
      const rule = item.assignments?.().find((candidate) => candidate.target.id === edit.rule.target.id)
      return rule ? { ...edit, item, rule } : undefined
    }
    return item.setEnabled ? { ...edit, item } : undefined
  })()
  const editUnavailable = !!edit && !activeEdit
  useEffect(() => {
    if (!editUnavailable) return
    review(undefined)
    notify('This extension changed. Review the refreshed settings and try again.')
  }, [editUnavailable])
  const missedBy =
    opening?.noMatch &&
    filter.query &&
    filter.query === opening.query &&
    filter.harness === opening.harness &&
    filter.project === opening.project
      ? (harnesses.find((p) => p.id === opening.harness)?.name ?? 'The harness')
      : undefined
  const miss = missedBy ? missedBy + ' returned no match for /' + filter.query + ' in this session.' : undefined
  const back = () => {
    if (edit || market) return true
    if (detail) {
      notify('')
      select(undefined)
      return true
    }
    if (collection) {
      browse(undefined)
      return true
    }
    return false
  }
  useImperativeHandle(onBack, () => back)
  useLayoutEffect(() => {
    if (detail) heading.current?.focus({ preventScroll: true })
    else if (last.current) {
      last.current.focus({ preventScroll: true })
      last.current = null
    }
  }, [detail?.id])
  const open = (item: InstalledExtension) => {
    if (document.activeElement instanceof HTMLElement) last.current = document.activeElement
    notify('')
    select({ id: item.id })
  }
  const rows: ExtensionRow[] = items
    .filter((i) => inScope(i, filter))
    .map((item) => {
      const { target } = item
      const profile = target.harnesses.find((p) => p.id === filter.harness)
      const single = profile && target.harnesses.length === 1 && target.project && target.project.id === filter.project
      const label = targetName(target)
      const matched = target.harnesses.filter((p) => !filter.harness || p.id === filter.harness)
      const visible = item.enabled === false ? [] : matched.filter((p) => !item.excluded?.includes(p.id))
      const scope = targetName({ ...target, harnesses: visible.length ? visible : matched })
      return {
        id: item.id,
        name: item.name,
        kind: item.kind,
        artwork: item.artwork,
        scope: label + ' · ' + target.source + (!visible.length ? (target.approval ? ' · Blocked' : ' · Off') : ''),
        discovered: item.enabled === undefined,
        description: [target.project?.name ?? 'Profile', target.source, item.version].filter(Boolean).join(' · '),
        providers: visible.map((p) => p.provider),
        summary:
          (!visible.length
            ? target.approval
              ? 'Blocked in '
              : 'Off in '
            : item.enabled === true
              ? 'Enabled in '
              : 'Listed in ') + scope,
        open: () => open(item),
        access:
          single && item.setEnabled && item.enabled !== undefined
            ? {
                label: item.name + ' · ' + label,
                enabled: item.enabled,
                change: (enabled) => review({ item, enabled })
              }
            : undefined
      }
    })
  const switchTo = (next: typeof section) => {
    go(next)
    browse(undefined)
    notify('')
    list.current?.scrollTo(0, 0)
  }
  const add = (server: ServerListing) => review({ server })
  const directoryInstalled = serverDirectory.filter((s) => items.some((i) => i.service === s.name))
  const remaining = (name: string) => {
    const used = new Set(items.filter((i) => i.service === name).map((i) => i.target.id))
    return targets.filter((target) => !used.has(target.id))
  }
  const extra =
    selected?.service && remaining(selected.service).length
      ? serverDirectory.find((s) => s.name === selected.service)
      : undefined
  const editTargets =
    activeEdit && 'server' in activeEdit && activeEdit.server ? remaining(activeEdit.server.name) : targets
  const finishEdit = (message: string) => {
    if (!activeEdit) return
    if (!('item' in activeEdit)) {
      switchTo('Installed')
      select(undefined)
      change(allExtensions)
    } else if ('rule' in activeEdit) {
      select({ id: activeEdit.item.id, lastRule: activeEdit.rule.target.id })
    }
    review(undefined)
    notify(message)
    refresh()
  }
  return (
    <div
      data-slot="extensions"
      className="relative flex min-h-0 flex-1 flex-col text-row"
      onKeyDown={(event) => {
        if (
          event.key === 'Escape' &&
          !event.defaultPrevented &&
          !event.nativeEvent.isComposing &&
          !edit &&
          event.currentTarget.contains(event.target as Node) &&
          !(event.target instanceof HTMLInputElement)
        ) {
          event.preventDefault()
          if (!back()) onClose()
        }
      }}
    >
      <div ref={list} className={cn('min-h-0 flex-1 overflow-y-auto', detail && 'hidden')}>
        <div className="mx-auto flex max-w-248 flex-col gap-6 px-16 pt-12 pb-16 @max-4xl/panel:px-8 @max-xl/panel:px-4 @max-xl/panel:pt-6">
          <LibraryHeader
            installed={showing}
            query={showing ? filter.query : search}
            search={updates ? undefined : showing ? (query) => change({ ...filter, query }) : type}
          >
            {(!updates || error) && (
              <IconButton
                label="Refresh local extensions"
                disabled={loading}
                onClick={() => {
                  notify('')
                  refresh()
                }}
              >
                <ArrowRotateCwIcon />
              </IconButton>
            )}
            {targets.length > 0 && (
              <Button className="rounded-full" disabled={loading} onClick={() => review({})}>
                <PlusIcon />
                Add MCP server
              </Button>
            )}
          </LibraryHeader>
          <nav aria-label="Extensions" className="-mx-1 flex flex-wrap items-center gap-1">
            {targets.length > 0 && (
              <Button
                variant="ghost"
                aria-pressed={!showing && !updates}
                className={cn('rounded-full', (showing || updates) && 'font-normal text-muted-foreground')}
                onClick={() => switchTo('Discover')}
              >
                Discover
              </Button>
            )}
            <Button
              variant="ghost"
              aria-pressed={showing}
              className={cn('rounded-full', !showing && 'font-normal text-muted-foreground')}
              onClick={() => switchTo('Installed')}
            >
              Installed{' '}
              {library && <span className="font-normal tabular-nums text-muted-foreground">{items.length}</span>}
            </Button>
            <Button
              variant="ghost"
              aria-pressed={updates}
              className={cn('rounded-full', !updates && 'font-normal text-muted-foreground')}
              onClick={() => switchTo('Updates')}
            >
              Updates {count > 0 && <span className="font-normal tabular-nums text-muted-foreground">{count}</span>}
            </Button>
            {!!library?.markets.length && (
              <Button
                size="sm"
                variant="outline"
                className="ml-auto rounded-full"
                disabled={loading}
                onClick={() => openMarket(true)}
              >
                Plugin marketplaces
              </Button>
            )}
          </nav>
          {error && <p role="alert">Could not read local extensions. Refresh to try again.</p>}
          {loading && (
            <p role="status" className="text-muted-foreground">
              Reading local extensions…
            </p>
          )}
          {library &&
            !loading &&
            (updates ? (
              <ExtensionUpdates library={library} refresh={refresh} />
            ) : showing ? (
              <div className="space-y-4">
                <LibraryFilters
                  projects={[{ id: 'profile-only', name: 'Profile defaults' }, ...projects]}
                  harnesses={harnesses}
                  value={filter}
                  change={change}
                />
                {opening?.project === 'profile-only' && filter.project === opening.project && (
                  <p role="status" className="text-muted-foreground">
                    This folder has no saved project match. Showing profile sources only.
                  </p>
                )}
                {miss && rows.length > 0 && (
                  <p role="status" className="text-muted-foreground">
                    {miss} Select a local result to check access.
                  </p>
                )}
                {notice && (
                  <p role="status" className="text-secondary-foreground">
                    {notice}
                  </p>
                )}
                {library.partial && (
                  <p role="status" className="text-muted-foreground">
                    Some local sources could not be read.
                  </p>
                )}
                {!rows.length ? (
                  <p role="status" className="py-16 text-center text-muted-foreground">
                    {items.length
                      ? 'No matching installed extensions'
                      : 'No extensions found in supported local sources.'}
                  </p>
                ) : (
                  <InstalledList rows={rows} />
                )}
              </div>
            ) : (
              <>
                {collection && (
                  <Button variant="ghost" size="sm" className="self-start" onClick={back}>
                    <ArrowLeftIcon />
                    All extensions
                  </Button>
                )}
                <Directory
                  collections={serverCollections}
                  offerings={serverDirectory}
                  items={directoryInstalled}
                  query={search}
                  kind=""
                  open={add}
                  install={add}
                  clear={() => {
                    type('')
                    browse(undefined)
                  }}
                  collection={collection}
                  selectCollection={browse}
                />
              </>
            ))}
        </div>
      </div>
      {detail && (
        <div className="min-h-0 flex-1 overflow-y-auto">
          <div className="mx-auto max-w-196 space-y-6 px-8 pt-8 pb-16 @max-md/panel:px-4">
            <Button ref={heading} variant="ghost" size="sm" className="-ml-2 text-muted-foreground" onClick={back}>
              <ArrowLeftIcon />
              Installed
            </Button>
            {notice && (
              <p role="status" className="text-secondary-foreground">
                {notice}
              </p>
            )}
            {loading ? (
              <p role="status">Reading local extensions…</p>
            ) : selected ? (
              <Selection
                item={selected}
                filter={filter}
                lastRule={detail.lastRule}
                miss={selected.kind === 'Skill' ? miss : undefined}
                change={review}
                extra={extra}
              />
            ) : (
              <p role="alert">This source is no longer available. Return to Installed and refresh.</p>
            )}
          </div>
        </div>
      )}
      {market && library && (
        <PluginMarketplace
          markets={library.markets}
          installed={updates}
          close={() => openMarket(false)}
          refresh={refresh}
        />
      )}
      {activeEdit && (
        <ExtensionEdit
          edit={activeEdit}
          targets={editTargets}
          close={() => review(undefined)}
          refresh={refresh}
          reloading={loading}
          done={finishEdit}
        />
      )}
    </div>
  )
}
