// DRAFT (GEN-414), not approved: one provider's models on a page of their own inside Settings →
// Providers. A family is named once and its versions stand beside it, so forty models read as about
// ten lines. Nothing here is connected. Delete once it is built.
import { useState } from 'react'
import { ProviderTile } from '@/components/settings/provider-parts'
import { SettingsNote } from '@/components/settings/settings-rows'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { IconButton } from '@/components/ui/icon-button'
import { ChevronLeftMdIcon, ChevronRightMdIcon, SearchIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { RowButton } from '@/components/ui/row-button'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { cn } from '@/lib/class-names'
import type { ModelSource, ProviderModelsView } from './shown-models-samples-draft'

type Listed = 'all' | 'shown' | 'hidden'
type Family = { name: string; models: { name: string; version: string }[] }
/** More than this and the sources start folded. */
const foldFrom = 80

/** `glm-5.3-flash` is glm's 5.3-flash, and `qwen4-max` is qwen's 4-max. */
const split = (name: string) => {
  const family = name.match(/^[a-z]+/i)?.[0] ?? name
  return { family, version: name.slice(family.length).replace(/^[-\s]+/, '') }
}

/** Families of two or more, newest version first. A model alone keeps its whole name under Other. */
export function families(names: string[]): Family[] {
  const byName = new Map<string, Family['models']>()
  for (const name of names) {
    const { family, version } = split(name)
    byName.set(family, [...(byName.get(family) ?? []), { name, version }])
  }
  const grouped = [...byName].map(([name, models]) => ({ name, models }))
  const alone = grouped.filter(({ models }) => models.length === 1).flatMap(({ models }) => models)
  const newestFirst = (a: { version: string }, b: { version: string }) =>
    b.version.localeCompare(a.version, 'en', { numeric: true })
  return [
    ...grouped
      .filter(({ models }) => models.length > 1)
      .map(({ name, models }) => ({ name, models: models.toSorted(newestFirst) })),
    ...(alone.length ? [{ name: 'Other', models: alone.map(({ name }) => ({ name, version: name })) }] : [])
  ]
}

type SourceProps = {
  source: ModelSource
  /** `families` names a family once; `names` is the plain grid it is compared with. */
  layout: 'families' | 'names'
  listed: Listed
  query: string
  shown: Set<string>
  startsOpen: boolean
  onShow: (names: string[], show: boolean) => void
}

function Source({ source, layout, listed, query, shown, startsOpen, onShow }: SourceProps) {
  const [opened, setOpened] = useState(startsOpen)
  const key = (name: string) => `${source.id}/${name}`
  const wanted = query.trim().toLowerCase()
  const names = source.names.filter(
    (name) => name.toLowerCase().includes(wanted) && (listed === 'all' || shown.has(key(name)) === (listed === 'shown'))
  )
  if (!names.length) return null
  // A search or a filter leaves few enough to lay out.
  const open = opened || !!wanted || listed === 'shown'
  const count = source.names.filter((name) => shown.has(key(name))).length
  // The button acts on what is listed, never on models a search or a filter left out.
  const everything = names.every((name) => shown.has(key(name)))
  // Grouped before filtering, so a model keeps its family while searching.
  const grouped = families(source.names)
    .map((family) => ({ ...family, models: family.models.filter(({ name }) => names.includes(name)) }))
    .filter(({ models }) => models.length)
  return (
    <section aria-label={source.label ?? 'Models'} className="flex flex-col px-4 py-2">
      <header className="flex h-control-md items-center gap-2">
        {source.label ? (
          <RowButton
            aria-expanded={open}
            onClick={() => setOpened(!open)}
            className="-ml-2 h-control-xs w-auto gap-1.5 rounded-md px-2 text-row font-medium"
          >
            <ChevronRightMdIcon
              className={cn(
                'size-3.5 text-muted-foreground transition-transform motion-reduce:transition-none',
                open && 'rotate-90'
              )}
            />
            {source.label}
          </RowButton>
        ) : null}
        {source.label ? (
          <span className="text-xs text-muted-foreground tabular-nums">
            {count} of {source.names.length}
          </span>
        ) : null}
        <Button size="xs" variant="ghost" className="ml-auto" onClick={() => onShow(names.map(key), !everything)}>
          {everything ? 'Hide all' : 'Show all'}
        </Button>
      </header>
      {!open ? null : layout === 'names' ? (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(12rem,1fr))] gap-x-4 pb-1">
          {names.map((name) => (
            <label key={name} className="flex h-control-sm min-w-0 items-center gap-2 text-row">
              <Checkbox checked={shown.has(key(name))} onCheckedChange={(next) => onShow([key(name)], next === true)} />
              <span className={cn('truncate', !shown.has(key(name)) && 'text-muted-foreground')}>{name}</span>
            </label>
          ))}
        </div>
      ) : (
        <div className="flex flex-col gap-1 pb-1">
          {grouped.map((family) => (
            <div key={family.name} role="group" aria-label={family.name} className="flex flex-wrap gap-x-3">
              <span className="flex h-control-sm w-24 shrink-0 items-center truncate text-row text-muted-foreground">
                {family.name}
              </span>
              <div className="flex min-w-0 flex-1 basis-64 flex-wrap items-center gap-1">
                {family.models.map(({ name, version }) => {
                  const on = shown.has(key(name))
                  return (
                    <Button
                      key={name}
                      size="xs"
                      variant={on ? 'outline' : 'ghost'}
                      aria-pressed={on}
                      aria-label={name}
                      // ui-check-ignore box: an invisible edge, so a model keeps its width when it is shown
                      className={cn('font-normal', !on && 'border border-transparent text-muted-foreground')}
                      onClick={() => onShow([key(name)], !on)}
                    >
                      {version || name}
                    </Button>
                  )
                })}
              </div>
            </div>
          ))}
        </div>
      )}
    </section>
  )
}

export function ProviderModelsPage({
  view,
  keep,
  layout = 'families',
  initialListed = 'all',
  initialQuery = ''
}: {
  view: ProviderModelsView
  /** The names shown at first; every model when left out. */
  keep?: string[]
  layout?: SourceProps['layout']
  initialListed?: Listed
  initialQuery?: string
}) {
  const all = view.sources.flatMap(({ id, names }) => names.map((name) => ({ key: `${id}/${name}`, name })))
  const [shown, setShown] = useState(
    () => new Set(all.filter(({ name }) => !keep || keep.includes(name)).map(({ key }) => key))
  )
  const [listed, setListed] = useState(initialListed)
  const [query, setQuery] = useState(initialQuery)
  const nothing = !all.some(
    ({ key, name }) =>
      name.toLowerCase().includes(query.trim().toLowerCase()) &&
      (listed === 'all' || shown.has(key) === (listed === 'shown'))
  )
  return (
    <section aria-label={`${view.provider.name} models`} className="flex flex-col gap-3">
      <header className="flex items-center gap-2">
        <IconButton size="sm" label="Back to providers" className="text-muted-foreground">
          <ChevronLeftMdIcon />
        </IconButton>
        <ProviderTile mark={view.provider} />
        <h2 className="text-row font-medium">{view.provider.name}</h2>
        <span className="text-xs text-muted-foreground tabular-nums">
          {shown.size} of {all.length} models shown
        </span>
      </header>
      <div className="flex flex-wrap items-center gap-2">
        <div className="flex h-control-md min-w-48 flex-1 items-center gap-1.5 rounded-lg bg-inset px-3 focus-field-within">
          <SearchIcon className="size-3.5 shrink-0 text-muted-foreground" />
          <Input
            variant="plain"
            className="h-full"
            placeholder="Find a model"
            aria-label={`Find a ${view.provider.name} model`}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
        </div>
        <ToggleGroup
          type="single"
          aria-label="Models listed"
          value={listed}
          onValueChange={(next) => next && setListed(next as Listed)}
        >
          <ToggleGroupItem value="all">All</ToggleGroupItem>
          <ToggleGroupItem value="shown">Shown</ToggleGroupItem>
          <ToggleGroupItem value="hidden">Hidden</ToggleGroupItem>
        </ToggleGroup>
      </div>
      <div className="surface-inset flex flex-col py-1">
        {view.sources.map((source) => (
          <Source
            key={source.id}
            source={source}
            layout={layout}
            listed={listed}
            query={query}
            shown={shown}
            startsOpen={all.length < foldFrom}
            onShow={(keys, show) =>
              setShown((current) => {
                const next = new Set(current)
                for (const key of keys) {
                  if (show) next.add(key)
                  else next.delete(key)
                }
                return next
              })
            }
          />
        ))}
        {nothing ? <SettingsNote>No model matches.</SettingsNote> : null}
      </div>
      <p className="px-4 text-xs text-muted-foreground">
        A hidden model leaves the model picker, and agents cannot start sessions with it. Sessions that already use it
        keep working. New models show by themselves.
      </p>
    </section>
  )
}
