import { Check, ChevronDown } from 'lucide-react'
import { useState } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import type { ProviderView } from '@/components/session-list/session-list-view'
import { Button } from '@/components/ui/button'
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { cn } from '@/lib/class-names'
import type { EffortView, FastModeView, ModelView, SessionOptionView } from './composer-view'
import { EffortPanel } from './effort-panel'

type PickerStep = 'models' | 'effort'

type ModelOptionsPickerProps = {
  /** The Session's provider. Fixed for the Session (D-6), so it is shown, never picked. */
  provider: ProviderView
  /** Names the provider instance when the user has more than one, e.g. two accounts. */
  instanceName?: string
  models: ModelView[]
  modelId: string
  effort?: EffortView
  fast?: FastModeView
  /** Other provider-neutral options, shown under the effort slider. */
  options: SessionOptionView[]
  onModelChange: (id: string) => void
  onEffortChange: (id: string) => void
  onFastChange: (enabled: boolean) => void
  onOptionChange: (id: string, value: string | boolean) => void
  /** Fixtures only: render open on a step and stay open when focus moves, so several open states can sit on one page. */
  defaultOpen?: PickerStep
}

/**
 * Model and options inside a Session (D-6), in two steps: pick a model, then set how it works
 * (effort, fast mode, other options). The model name in the second step leads back to the list.
 */
export function ModelOptionsPicker({
  provider,
  instanceName,
  models,
  modelId,
  effort,
  fast,
  options,
  onModelChange,
  onEffortChange,
  onFastChange,
  onOptionChange,
  defaultOpen
}: ModelOptionsPickerProps) {
  const [open, setOpen] = useState(defaultOpen !== undefined)
  const [step, setStep] = useState<PickerStep>(defaultOpen ?? 'models')
  const model = models.find((candidate) => candidate.id === modelId)
  const effortLabel = model?.effortLevels?.find((level) => level.id === effort?.valueId)?.label
  const summary = [
    effortLabel,
    model?.fastMode && fast?.enabled ? 'Fast' : undefined,
    ...options.map((option) => {
      if (option.kind === 'select') return option.values.find((value) => value.id === option.valueId)?.label
      return option.value ? option.label : undefined
    })
  ].filter((label): label is string => label !== undefined)
  const providerName = instanceName ? `${provider.name} · ${instanceName}` : provider.name

  const hasSettings = (candidate: ModelView) =>
    (candidate.effortLevels?.length ?? 0) > 1 || candidate.fastMode === true || options.length > 0

  const chooseModel = (candidate: ModelView) => {
    onModelChange(candidate.id)
    if (hasSettings(candidate)) setStep('effort')
    else setOpen(false)
  }

  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next)
        if (next) setStep('models')
      }}
    >
      <PopoverTrigger asChild>
        <Button variant="ghost" size="xs" className="max-w-72" aria-label={`Model and options, ${providerName}`}>
          <ProviderMark provider={provider} />
          <span className="truncate">
            <span className="text-chat-foreground">{model?.label ?? 'Model'}</span>
            {summary.map((label) => (
              <span key={label}> · {label}</span>
            ))}
          </span>
          <ChevronDown />
        </Button>
      </PopoverTrigger>
      <PopoverContent
        side="top"
        align="end"
        className="flex w-80 flex-col p-0"
        onFocusOutside={defaultOpen ? (event) => event.preventDefault() : undefined}
      >
        {step === 'effort' && model ? (
          <EffortPanel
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
            <CommandInput placeholder="Search models" />
            <CommandList className="max-h-72 p-1">
              <CommandEmpty>No model matches.</CommandEmpty>
              <CommandGroup heading={providerName}>
                {models.map((candidate) => (
                  <CommandItem key={candidate.id} value={`${candidate.label} ${candidate.id}`} onSelect={() => chooseModel(candidate)}>
                    <ProviderMark provider={provider} className="self-start pt-0.5" />
                    <span className="flex min-w-0 flex-1 flex-col">
                      <span className="truncate">{candidate.label}</span>
                      {candidate.description ? <span className="truncate text-xs text-muted-foreground">{candidate.description}</span> : null}
                    </span>
                    <Check className={cn('ml-auto', candidate.id !== modelId && 'invisible')} />
                  </CommandItem>
                ))}
              </CommandGroup>
            </CommandList>
          </Command>
        )}
      </PopoverContent>
    </Popover>
  )
}
