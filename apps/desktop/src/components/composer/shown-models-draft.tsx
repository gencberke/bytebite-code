// PLANNED (D-106, approved by the owner 2027-01-01): one provider's models on a page of their own
// inside Settings → Providers. The app does not do this yet. Delete this preview when it is built.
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
/** More than this and the sources start folded. */
const foldFrom = 80

type SourceProps = {
  source: ModelSource
  listed: Listed
  query: string
  shown: Set<string>
  startsOpen: boolean
  onShow: (names: string[], show: boolean) => void
}

function Source({ source, listed, query, shown, startsOpen, onShow }: SourceProps) {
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
      {open ? (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(12rem,1fr))] gap-x-4 pb-1">
          {names.map((name) => (
            <label key={name} className="flex h-control-sm min-w-0 items-center gap-2 text-row">
              <Checkbox checked={shown.has(key(name))} onCheckedChange={(next) => onShow([key(name)], next === true)} />
              <span className={cn('truncate', !shown.has(key(name)) && 'text-muted-foreground')}>{name}</span>
            </label>
          ))}
        </div>
      ) : null}
    </section>
  )
}

export function ProviderModelsPage({
  view,
  keep,
  initialListed = 'all',
  initialQuery = ''
}: {
  view: ProviderModelsView
  /** The names shown at first; every model when left out. */
  keep?: string[]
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
