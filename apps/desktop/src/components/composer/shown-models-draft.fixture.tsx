// DRAFT (GEN-414), not approved: choosing a provider's models where the provider itself is set up.
// The owner decided on 2027-01-01 that agents cannot use a hidden model and that new models show by
// themselves. Nothing here is connected. Delete once it is built.
import { useState } from 'react'
import { ProviderTile } from '@/components/settings/provider-parts'
import { SettingsPage } from '@/components/settings/settings-page'
import { SettingsGroup, SettingsNote } from '@/components/settings/settings-rows'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { CheckCircleIcon, ChevronRightMdIcon, DotsHorizontalIcon, SearchIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { RowButton } from '@/components/ui/row-button'
import { Switch } from '@/components/ui/switch'
import { defineFixture } from '@/fixtures/define-fixture'
import { cn } from '@/lib/class-names'
import { longCatalog, type DraftProvider } from './model-picker-parts'

const versions: Record<string, string> = {
  claude: '2.1.311',
  codex: '0.180.0',
  antigravity: '1.6.4',
  opencode: '2.4.5'
}
/** A list this long gets its own search. */
const searchFrom = 8

function ProviderModels({
  entry,
  hiddenAtFirst = [],
  open
}: {
  entry: DraftProvider
  hiddenAtFirst?: string[]
  open: boolean
}) {
  const [expanded, setExpanded] = useState(open)
  const [hidden, setHidden] = useState(hiddenAtFirst)
  const [query, setQuery] = useState('')
  const { models, provider } = entry
  const shown = models.length - hidden.length
  const listed = models.filter(({ label }) => label.toLowerCase().includes(query.trim().toLowerCase()))
  return (
    <div className="flex flex-col px-4 py-3">
      <div className="flex items-center gap-3">
        <ProviderTile mark={provider} />
        <span className="min-w-0 flex-1 truncate text-row">{provider.name}</span>
        <span className="flex items-center gap-1.5 text-xs text-muted-foreground tabular-nums">
          <CheckCircleIcon className="size-3.5 text-status-success" />
          <span className="text-foreground">Ready</span>
          {versions[entry.id]}
        </span>
        <IconButton size="xs" label={`${provider.name} actions`} className="text-muted-foreground">
          <DotsHorizontalIcon />
        </IconButton>
      </div>
      {/* Starts under the name, so the models read as this provider's. */}
      <div className="flex flex-col pl-8">
        <div className="flex h-control-sm items-center">
          <RowButton
            aria-expanded={expanded}
            onClick={() => setExpanded(!expanded)}
            className="h-control-xs w-auto gap-1.5 rounded-md px-2 text-xs text-muted-foreground"
          >
            <ChevronRightMdIcon
              className={cn('size-3.5 transition-transform motion-reduce:transition-none', expanded && 'rotate-90')}
            />
            <span className="tabular-nums">
              {hidden.length ? `${shown} of ${models.length} models shown` : `All ${models.length} models shown`}
            </span>
          </RowButton>
          {expanded && hidden.length ? (
            <Button size="xs" variant="ghost" className="ml-auto" onClick={() => setHidden([])}>
              Show all
            </Button>
          ) : null}
        </div>
        {expanded ? (
          <div className="flex flex-col pt-1 pl-2">
            {models.length >= searchFrom ? (
              <div className="mb-1 flex h-control-sm items-center gap-1.5 rounded-md bg-inset px-2 focus-field-within">
                <SearchIcon className="size-3.5 shrink-0 text-muted-foreground" />
                <Input
                  variant="plain"
                  className="h-full"
                  placeholder="Find a model"
                  aria-label={`Find a ${provider.name} model`}
                  value={query}
                  onChange={(event) => setQuery(event.target.value)}
                />
              </div>
            ) : null}
            {listed.map(({ id, label }) => {
              const on = !hidden.includes(id)
              return (
                <label key={id} className="flex min-h-control-md items-center gap-3 text-row">
                  <span className={cn('min-w-0 flex-1 truncate', !on && 'text-muted-foreground')}>{label}</span>
                  {id === 'sonnet' ? (
                    <span className="text-xs text-muted-foreground">Default in ledger-api</span>
                  ) : null}
                  <Switch
                    aria-label={`Show ${label}`}
                    checked={on}
                    // The last one stays, or this provider could not start a Session.
                    disabled={on && shown === 1}
                    onCheckedChange={(next) =>
                      setHidden((current) => (next ? current.filter((entry) => entry !== id) : [...current, id]))
                    }
                  />
                </label>
              )
            })}
            {listed.length ? null : <p className="py-2 text-xs text-muted-foreground">No model matches.</p>}
          </div>
        ) : null}
      </div>
    </div>
  )
}

function Providers({ open }: { open: string[] }) {
  return (
    <SettingsPage pageId="providers" onPageChange={() => undefined} onClose={() => undefined}>
      <SettingsGroup title="Providers" showTitle={false}>
        {longCatalog.map((entry) => (
          <ProviderModels
            key={entry.id}
            entry={entry}
            open={open.includes(entry.id)}
            hiddenAtFirst={entry.id === 'claude' ? ['haiku'] : entry.id === 'opencode' ? ['kimi-k3', 'grok-code'] : []}
          />
        ))}
        <SettingsNote>
          A hidden model leaves the model picker, and agents cannot start sessions with it. Sessions that already use it
          keep working. New models show by themselves.
        </SettingsNote>
      </SettingsGroup>
    </SettingsPage>
  )
}

const page = (open: string[], width = 1100) =>
  defineFixture({
    width,
    render: () => (
      <div className="h-200">
        <Providers open={open} />
      </div>
    )
  })

export const folded = page([])
export const claudeOpen = page(['claude'])
export const longList = page(['opencode'])
export const narrow = page(['claude'], 520)
