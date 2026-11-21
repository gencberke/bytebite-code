// Design (pending owner choice, 2026-11-21): the harness moves into the model picker, so the
// composer shows one provider mark and one chip for what runs the session. Three layouts are
// drawn for the owner to choose from; none is wired to the engine. The effort step stays the
// existing `EffortPanel`.
import { Check, ChevronDown, Lock } from 'lucide-react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Button } from '@/components/ui/button'
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'
import type { ProviderView } from '@/components/session-list/session-list-view'
import type { ModelView } from './composer-view'

export type HarnessView = {
  id: string
  provider: ProviderView
  /** Tells two instances of one provider apart, e.g. "Work". */
  name?: string
  unavailableReason?: string
  models: ModelView[]
}

export type HarnessLayout = 'rail' | 'icon-rail' | 'grouped'

type HarnessModelPanelProps = {
  layout: HarnessLayout
  harnesses: HarnessView[]
  harnessId: string
  modelId: string
  /** A started session keeps its harness (D-6): the others stay visible but cannot be picked. */
  locked?: boolean
  onHarnessChange: (id: string) => void
  onModelChange: (harnessId: string, modelId: string) => void
}

export const harnessLabel = (harness: HarnessView) =>
  harness.name ? `${harness.provider.name} · ${harness.name}` : harness.provider.name

const lockedNote = 'Start a new session to use another harness.'

/** The chip under the composer: one mark, the model and its effort, never cut. */
export function HarnessModelChip({ harness, model, effort }: { harness: HarnessView; model: string; effort: string }) {
  return (
    <Button variant="ghost" aria-label={`Model and options, ${harnessLabel(harness)}`}>
      <ProviderMark provider={harness.provider} />
      <span className="flex min-w-0 items-baseline">
        <span className="min-w-0 truncate text-chat-foreground">{model}</span>
        <span className="shrink-0 whitespace-pre">{` · ${effort}`}</span>
      </span>
      <ChevronDown />
    </Button>
  )
}

/** The open picker's content. A popover in the app; drawn in place for the fixtures. */
export function HarnessModelPanel(props: HarnessModelPanelProps) {
  const { layout } = props
  return (
    <div
      data-slot="harness-model-panel"
      className={cn('surface-floating flex overflow-hidden', layout === 'grouped' ? 'w-80' : layout === 'rail' ? 'w-120' : 'w-92')}
    >
      {layout === 'rail' ? <NamedRail {...props} /> : layout === 'icon-rail' ? <IconRail {...props} /> : null}
      <div className="flex min-w-0 flex-1 flex-col">
        <ModelList {...props} />
        {props.locked && layout !== 'grouped' ? <LockedNote /> : null}
      </div>
    </div>
  )
}

/** Option A: a named, scrolling harness column beside the models. */
function NamedRail({ harnesses, harnessId, locked, onHarnessChange }: HarnessModelPanelProps) {
  return (
    <div role="radiogroup" aria-label="Harness" className="flex max-h-72 w-44 shrink-0 flex-col gap-0.5 overflow-y-auto bg-inset p-1">
      {harnesses.map((harness) => {
        const current = harness.id === harnessId
        const unavailable = harness.unavailableReason !== undefined
        const blocked = (locked && !current) || unavailable
        return (
          <RowButton
            key={harness.id}
            variant="menu"
            role="radio"
            aria-checked={current}
            current={current}
            disabled={blocked}
            onClick={() => onHarnessChange(harness.id)}
            // ui-check-ignore disabled-opacity: a locked or unavailable harness stays legible; its text steps down instead
            className={cn('items-start data-[current=true]:bg-accent disabled:opacity-100', blocked && 'text-muted-foreground')}
          >
            <ProviderMark provider={harness.provider} className={cn('mt-0.5', blocked && 'opacity-50')} />
            <span className="flex min-w-0 flex-col">
              <span className="truncate">{harness.provider.name}</span>
              {harness.name || unavailable ? (
                <span className="truncate text-xs text-muted-foreground">
                  {unavailable ? 'Not signed in' : harness.name}
                </span>
              ) : null}
            </span>
          </RowButton>
        )
      })}
    </div>
  )
}

/** Option B: a narrow strip of marks; the models' heading names the harness. */
function IconRail({ harnesses, harnessId, locked, onHarnessChange }: HarnessModelPanelProps) {
  const shown = locked ? harnesses.filter((harness) => harness.id === harnessId) : harnesses
  return (
    <div role="radiogroup" aria-label="Harness" className="flex w-11 shrink-0 flex-col items-center gap-1 bg-inset py-1.5">
      {shown.map((harness) => {
        const current = harness.id === harnessId
        const unavailable = harness.unavailableReason !== undefined
        return (
          <IconButton
            key={harness.id}
            size="md"
            side="left"
            role="radio"
            aria-checked={current}
            // Two instances of one provider share a mark here; only the tooltip and heading tell them apart.
            label={unavailable ? `${harnessLabel(harness)} · ${harness.unavailableReason}` : harnessLabel(harness)}
            disabled={unavailable}
            onClick={() => onHarnessChange(harness.id)}
            className={cn('rounded-full', current ? 'bg-accent text-foreground' : 'text-muted-foreground')}
          >
            <ProviderMark provider={harness.provider} />
          </IconButton>
        )
      })}
    </div>
  )
}

function ModelList({ layout, harnesses, harnessId, modelId, locked, onModelChange }: HarnessModelPanelProps) {
  const current = harnesses.find((harness) => harness.id === harnessId) ?? harnesses[0]!
  // Option C lists every harness; picking a model from another one switches the harness.
  const groups = layout === 'grouped' ? harnesses : [current]
  return (
    <Command loop className="min-h-0 flex-1">
      <CommandInput placeholder="Search models" />
      <CommandList className="max-h-72">
        <CommandEmpty>No model matches.</CommandEmpty>
        {groups.map((harness) => {
          const own = harness.id === harnessId
          const unavailable = harness.unavailableReason !== undefined
          if (layout === 'grouped' && ((locked && !own) || unavailable))
            return (
              <div
                key={harness.id}
                className="flex items-center gap-2 px-2 py-1.5 text-xs text-muted-foreground"
                aria-disabled="true"
              >
                <ProviderMark provider={harness.provider} className="opacity-50" />
                <span className="truncate">{harnessLabel(harness)}</span>
                <span className="ml-auto flex shrink-0 items-center gap-1">
                  <Lock className="size-3" />
                  {unavailable ? 'Not signed in' : 'New session only'}
                </span>
              </div>
            )
          return (
            <CommandGroup key={harness.id} heading={harnessLabel(harness)}>
              {harness.models.map((model) => (
                <CommandItem
                  key={model.id}
                  value={`${harness.id} ${model.label}`}
                  onSelect={() => onModelChange(harness.id, model.id)}
                  className={cn(model.description && 'py-1.5')}
                >
                  <ProviderMark provider={harness.provider} className="self-start pt-0.5" />
                  <span className="flex min-w-0 flex-1 flex-col">
                    <span className="truncate">{model.label}</span>
                    {model.description ? (
                      <span className="truncate text-xs text-muted-foreground">{model.description}</span>
                    ) : null}
                  </span>
                  <Check className={cn('ml-auto text-current', !(own && model.id === modelId) && 'invisible')} />
                </CommandItem>
              ))}
            </CommandGroup>
          )
        })}
      </CommandList>
    </Command>
  )
}

function LockedNote() {
  return (
    <p className="flex items-center gap-1.5 border-t border-border px-3 py-2 text-xs text-muted-foreground">
      <Lock className="size-3 shrink-0" />
      {lockedNote}
    </p>
  )
}
