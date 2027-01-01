// PLANNED (D-106, approved by the owner 2026-12-31): the model picker's parts by
// themselves, with the effort at every level. The app does not do this
// yet. Delete this preview when it is built.
import { useState, type CSSProperties, type ReactNode } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Command, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command'
import { CheckLgIcon } from '@/components/ui/icons'
import { defineFixture } from '@/fixtures/define-fixture'
import { cn } from '@/lib/class-names'
import { catalog, EffortStream, ModeToggles, ProviderFilter, signedOut, type DraftProvider } from './model-picker-parts'

const modelOf = (id: string) => catalog.flatMap((entry) => entry.models).find((model) => model.id === id)!
const violet = { '--primary': 'var(--syntax-function)' } as CSSProperties

const Row = ({ children }: { children: ReactNode }) => (
  <div className="flex items-start gap-6 bg-chat-canvas p-6 text-foreground">{children}</div>
)
const Column = ({ label, accent, children }: { label: string; accent?: CSSProperties; children: ReactNode }) => (
  <div className="flex flex-col gap-3" style={accent}>
    <span className="text-label">{label}</span>
    {children}
  </div>
)

function EffortSample({ modelId, valueId, disabled }: { modelId: string; valueId: string; disabled?: boolean }) {
  const [value, setValue] = useState(valueId)
  const levels = modelOf(modelId).efforts!
  return (
    <div className="surface-floating flex w-72 flex-col gap-1 p-3">
      <span className="text-row font-medium">{levels.find((level) => level.id === value)?.label}</span>
      <EffortStream levels={levels} valueId={value} onValueChange={setValue} disabled={disabled} />
    </div>
  )
}
const everyLevel = (modelId: string) =>
  modelOf(modelId).efforts!.map((level) => <EffortSample key={level.id} modelId={modelId} valueId={level.id} />)

export const effortFiveLevels = defineFixture({
  render: () => (
    <Row>
      <Column label="Five levels, default accent">{everyLevel('opus')}</Column>
      <Column label="Five levels, a violet accent" accent={violet}>
        {everyLevel('opus')}
      </Column>
    </Row>
  )
})
export const effortCodex = defineFixture({
  render: () => (
    <Row>
      <Column label="Codex, default accent">{everyLevel('codex-large')}</Column>
      <Column label="Codex, a violet accent" accent={violet}>
        {everyLevel('codex-large')}
      </Column>
    </Row>
  )
})
export const effortOther = defineFixture({
  render: () => (
    <Row>
      <Column label="Two levels">{everyLevel('gemini-pro')}</Column>
      <Column label="Three levels">{everyLevel('sonnet')}</Column>
      <Column label="Disabled">
        <EffortSample modelId="opus" valueId="max" disabled />
      </Column>
    </Row>
  )
})

function ModeSample({ modelId, initial = [] }: { modelId: string; initial?: string[] }) {
  const [active, setActive] = useState(initial)
  return (
    <div className="surface-floating flex w-72 items-center justify-between p-3">
      <span className="text-row font-medium">High</span>
      <ModeToggles
        modes={modelOf(modelId).modes!}
        activeIds={active}
        onToggle={(id) =>
          setActive((current) => (current.includes(id) ? current.filter((mode) => mode !== id) : [...current, id]))
        }
      />
    </div>
  )
}
export const modes = defineFixture({
  render: () => (
    <Row>
      <Column label="Off">
        <ModeSample modelId="opus" />
        <ModeSample modelId="codex-large" />
      </Column>
      <Column label="On">
        <ModeSample modelId="opus" initial={['ultracode']} />
        <ModeSample modelId="codex-large" initial={['fast']} />
      </Column>
    </Row>
  )
})

function FilterSample({
  label,
  list = catalog,
  initialOpen = false,
  initialFilters = []
}: {
  label: string
  list?: DraftProvider[]
  initialOpen?: boolean
  initialFilters?: string[]
}) {
  const [open, setOpen] = useState(initialOpen)
  const [filters, setFilters] = useState(initialFilters)
  const shown = filters.length ? list.filter((entry) => filters.includes(entry.id)) : list
  return (
    <div className="pl-12">
      <Column label={label}>
        <div className="surface-floating relative w-72">
          <ProviderFilter
            list={list}
            filters={filters}
            open={open}
            onOpenChange={setOpen}
            onToggle={(id) =>
              setFilters((current) =>
                current.includes(id) ? current.filter((entry) => entry !== id) : [...current, id]
              )
            }
          />
          <Command loop defaultValue="Opus 5.5">
            <CommandInput placeholder="Search models" />
            <CommandList className="h-56 px-2">
              {shown.map((entry) => (
                <CommandGroup key={entry.id} heading={entry.provider.name}>
                  {entry.models.map((model) => (
                    <CommandItem key={model.id} value={model.label}>
                      <ProviderMark provider={entry.provider} />
                      <span className="min-w-0 flex-1 truncate">{model.label}</span>
                      <CheckLgIcon className={cn('text-current', model.id !== 'opus' && 'invisible')} />
                    </CommandItem>
                  ))}
                </CommandGroup>
              ))}
            </CommandList>
          </Command>
        </div>
      </Column>
    </div>
  )
}
export const providerFilter = defineFixture({
  render: () => (
    <Row>
      <FilterSample label="Closed" />
      <FilterSample label="Open" initialOpen />
      <FilterSample label="Open, one on, one signed out" initialOpen list={signedOut} initialFilters={['claude']} />
    </Row>
  )
})
