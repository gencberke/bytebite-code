import { CheckLgIcon } from '@/components/ui/icons'
import { useId, useState, type ReactNode } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import type { ProviderView } from '@/components/session-list/session-list-view'
import { Button } from '@/components/ui/button'
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command'
import { SelectButton } from '@/components/ui/select-button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/class-names'
import type { EffortView, FastModeView, ModelView, SessionOptionView } from './composer-view'
import { EffortPanel } from './effort-panel'
import { HarnessLockedNote, HarnessRail, HarnessUnavailable, harnessLabel, type HarnessChoice } from './harness-rail'

type PickerStep = 'models' | 'effort'

type ModelOptionsPickerProps = {
  /** The provider that runs the Session, shown on the chip. */
  provider: ProviderView
  /**
   * The harnesses beside the models (GEN-192). On New session any available one can be picked;
   * a started session keeps its own (D-6) and passes no `onChange`.
   */
  harness?: HarnessChoice
  projectDefault?: ReactNode
  /** A surface with no mandatory model can return to an unconfigured choice. */
  onClear?: () => void
  /** End a temporary provider preview when the popover closes. */
  onClose?: () => void
  /** Names the provider instance when the user has more than one, e.g. two accounts. */
  instanceName?: string
  models: ModelView[]
  modelId: string
  effort?: EffortView
  fast?: FastModeView
  /** Other provider-neutral options, shown under the effort slider. */
  options: SessionOptionView[]
  /** Why the configured model and options cannot be edited. */
  disabledReason?: string
  onModelChange: (id: string) => void | Promise<void>
  onEffortChange: (id: string) => void
  onFastChange: (enabled: boolean) => void
  onOptionChange: (id: string, value: string | boolean) => void
  /** Fixtures only: render open on a step and stay open when focus moves, so several open states can sit on one page. */
  defaultOpen?: PickerStep
  /**
   * Which edge of the trigger the menu lines up with: `end` where the model closes the composer's
   * row, `start` where it leads the card composer's foot row, as the work mode's menu does.
   */
  align?: 'start' | 'end'
  /** A settings row that holds the picker: its button looks and is named like the row's other choices. */
  field?: { label: string; descriptionId: string }
}

/**
 * Open on the current model’s settings when available. Its name opens the model list.
 */
export function ModelOptionsPicker({
  provider,
  harness,
  projectDefault,
  onClear,
  onClose,
  instanceName,
  models,
  modelId,
  effort,
  fast,
  options,
  disabledReason,
  onModelChange,
  onEffortChange,
  onFastChange,
  onOptionChange,
  defaultOpen,
  field,
  align = 'end'
}: ModelOptionsPickerProps) {
  const [open, setOpen] = useState(defaultOpen !== undefined)
  const [step, setStep] = useState<PickerStep>(defaultOpen ?? 'models')
  const [changingModel, setChangingModel] = useState(false)
  const [requestedModel, setRequestedModel] = useState<string>()
  /** An unavailable harness chosen in the rail; its reason shows in place of the models. */
  const [unavailableId, setUnavailableId] = useState<string>()
  const model = models.find((candidate) => candidate.id === modelId)
  const summaryId = useId()
  const modelLabel = model?.label ?? (modelId || 'Model')
  const effortLabel = model?.effortLevels?.find((level) => level.id === effort?.valueId)?.label ?? effort?.valueId
  const summary = [
    effortLabel,
    (model?.fastMode || !model) && fast?.enabled ? 'Fast' : undefined,
    ...options.map((option) => {
      if (option.kind === 'select')
        return option.values.find((value) => value.id === option.valueId)?.label ?? option.valueId
      return option.value ? option.label : undefined
    })
  ].filter((label): label is string => label !== undefined)
  const currentHarness = harness?.instances.find((instance) => instance.id === harness.instanceId)
  const unavailable = harness?.onChange
    ? harness.instances.find((instance) => instance.id === unavailableId && instance.unavailableReason !== undefined)
    : undefined
  // A recovered or removed account ends the preview. It never selects itself.
  if (unavailableId !== undefined && !unavailable) setUnavailableId(undefined)
  const providerName =
    harness && currentHarness
      ? harnessLabel(currentHarness, harness.instances)
      : instanceName
        ? `${provider.name} · ${instanceName}`
        : provider.name

  const hasSettings = (candidate: ModelView) =>
    (candidate.effortLevels?.length ?? 0) > 1 || candidate.fastMode === true || options.length > 0

  const chooseModel = async (candidate: ModelView) => {
    if (changingModel) return
    setRequestedModel(candidate.id)
    if (candidate.id !== modelId || (requestedModel && candidate.id !== requestedModel)) {
      setChangingModel(true)
      try {
        await onModelChange(candidate.id)
      } finally {
        setChangingModel(false)
      }
    }
    if (hasSettings(candidate)) setStep('effort')
    else {
      setOpen(false)
      onClose?.()
    }
  }

  const trigger = {
    'data-model-picker': '',
    'aria-label': field
      ? `${field.label}, ${[modelLabel, ...summary].join(' · ')}`
      : `Model and options, ${providerName}`,
    'aria-describedby': field ? field.descriptionId : summaryId,
    title: [modelLabel, ...summary].join(' · ')
  }
  const face = (
    <>
      <ProviderMark provider={provider} />
      <span
        id={summaryId}
        // The effort wraps out of the one line once it no longer fits beside the name. The provider
        // mark stays when the row has no room for a readable name either.
        className="flex max-h-single-line min-w-0 flex-wrap items-baseline overflow-hidden @max-[8rem]/controls:sr-only"
      >
        <span className="max-w-full min-w-0 shrink-0 truncate text-chat-foreground">{modelLabel}</span>
        {summary.length > 0 ? (
          <span className="shrink-0 whitespace-pre @max-[12rem]/controls:sr-only">{' · ' + summary.join(' · ')}</span>
        ) : null}
      </span>
    </>
  )

  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next)
        if (!next) onClose?.()
        if (next) {
          setRequestedModel(undefined)
          setStep(model && hasSettings(model) ? 'effort' : 'models')
        }
        setUnavailableId(undefined)
      }}
    >
      <PopoverTrigger asChild>
        {field ? (
          <SelectButton {...trigger}>
            <span className="flex min-w-0 items-center gap-1.5">{face}</span>
          </SelectButton>
        ) : (
          <Button variant="ghost" size="xs" className="max-w-80" {...trigger}>
            {face}
          </Button>
        )}
      </PopoverTrigger>
      <PopoverContent
        side="top"
        align={align}
        className={cn('flex p-0', harness ? 'w-92 overflow-hidden' : 'w-80')}
        onFocusOutside={defaultOpen ? (event) => event.preventDefault() : undefined}
      >
        {harness ? (
          <HarnessRail
            {...harness}
            onChange={
              harness.onChange &&
              ((id) => {
                setUnavailableId(undefined)
                setRequestedModel(undefined)
                setStep('models')
                harness.onChange?.(id)
              })
            }
            onShowUnavailable={setUnavailableId}
          />
        ) : null}
        <div className="flex min-w-0 flex-1 flex-col">
          {unavailable && harness ? (
            <HarnessUnavailable
              label={harnessLabel(unavailable, harness.instances)}
              reason={unavailable.unavailableReason ?? ''}
            />
          ) : disabledReason ? (
            <p className="p-3 text-xs text-muted-foreground">{disabledReason}</p>
          ) : step === 'effort' && model && (!requestedModel || requestedModel === modelId) ? (
            <EffortPanel
              autoFocus={defaultOpen === undefined}
              provider={provider}
              model={model}
              effort={effort}
              fast={fast}
              options={options}
              onEffortChange={onEffortChange}
              onFastChange={onFastChange}
              onOptionChange={onOptionChange}
              onShowModels={() => setStep('models')}
            />
          ) : (
            <Command loop>
              <CommandInput autoFocus={defaultOpen === undefined} placeholder="Search models" />
              <CommandList>
                <CommandEmpty>{models.length ? 'No model matches.' : 'No models available yet.'}</CommandEmpty>
                <CommandGroup heading={providerName}>
                  {models.map((candidate) => (
                    <CommandItem
                      key={candidate.id}
                      value={`${candidate.label} ${candidate.id}`}
                      disabled={changingModel}
                      onSelect={() => void chooseModel(candidate)}
                      className={cn(candidate.description && 'py-1.5')}
                    >
                      <ProviderMark provider={provider} className="self-start pt-0.5" />
                      <span className="flex min-w-0 flex-1 flex-col">
                        <span className="truncate">{candidate.label}</span>
                        {candidate.description ? (
                          <span className="truncate text-xs text-muted-foreground">{candidate.description}</span>
                        ) : null}
                      </span>
                      <CheckLgIcon className={cn('ml-auto text-current', candidate.id !== modelId && 'invisible')} />
                    </CommandItem>
                  ))}
                </CommandGroup>
              </CommandList>
            </Command>
          )}
          {!unavailable && !changingModel ? projectDefault : null}
          {onClear && !changingModel && !disabledReason && step === 'models' && (
            <Button
              size="xs"
              variant="ghost"
              className="m-1 self-start text-muted-foreground"
              onClick={() => {
                onClear()
                setOpen(false)
                onClose?.()
              }}
            >
              Clear model
            </Button>
          )}
          {harness && !harness.onChange && step === 'models' ? <HarnessLockedNote /> : null}
        </div>
      </PopoverContent>
    </Popover>
  )
}
