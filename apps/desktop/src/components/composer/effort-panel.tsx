import { useEffect, useRef } from 'react'
import { ArrowRotateCcwIcon, ChevronRightMdIcon, FlashIcon } from '@/components/ui/icons'
import { ProviderMark } from '@/components/session-list/provider-mark'
import type { ProviderView } from '@/components/session-list/session-list-view'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { Switch } from '@/components/ui/switch'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { cn } from '@/lib/class-names'
import type { EffortView, FastModeView, ModelView, SessionOptionView } from './composer-view'
import { EffortSlider } from './effort-slider'

type EffortPanelProps = {
  autoFocus?: boolean
  provider: ProviderView
  model: ModelView
  effort?: EffortView
  fast?: FastModeView
  options: SessionOptionView[]
  onEffortChange: (id: string) => void
  onFastChange: (enabled: boolean) => void
  onOptionChange: (id: string, value: string | boolean) => void
  onShowModels: () => void
}

/** How hard the chosen model works, and its other options. */
export function EffortPanel({
  autoFocus = false,
  provider,
  model,
  effort,
  fast,
  options,
  onEffortChange,
  onFastChange,
  onOptionChange,
  onShowModels
}: EffortPanelProps) {
  const panel = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!autoFocus) return
    // Radix registers the slider thumb after the panel's first render.
    const frame = requestAnimationFrame(() => {
      const target =
        panel.current?.querySelector<HTMLElement>('[role="slider"]:not([data-disabled])') ??
        panel.current?.querySelector<HTMLElement>('button:not(:disabled)')
      target?.focus()
    })
    return () => cancelAnimationFrame(frame)
  }, [autoFocus])
  const levels = model.effortLevels ?? []
  const current = levels.find((level) => level.id === effort?.valueId)
  const fallback = levels.find((level) => level.id === effort?.defaultId)

  return (
    <div ref={panel} className="flex flex-col gap-3 p-3">
      <div className="grid grid-cols-[1.75rem_1fr_1.75rem] items-start gap-2">
        {model.fastMode && fast ? <FastToggle fast={fast} onFastChange={onFastChange} /> : <span />}
        <div className="flex min-w-0 flex-col items-center">
          <span className="text-row font-medium text-foreground">{current?.label ?? model.label}</span>
          <Button
            variant="ghost"
            size="2xs"
            aria-label={`Change model, ${model.label}`}
            onClick={onShowModels}
            className="max-w-full px-1 font-normal text-muted-foreground hover:text-foreground"
          >
            <ProviderMark provider={provider} />
            <span className="truncate">{model.label}</span>
            <ChevronRightMdIcon />
          </Button>
        </div>
        {effort && fallback ? (
          <IconButton
            side="top"
            label={`Reset to ${fallback.label}`}
            className="text-muted-foreground"
            disabled={effort.valueId === effort.defaultId || effort.disabledReason !== undefined}
            onClick={() => onEffortChange(effort.defaultId)}
          >
            <ArrowRotateCcwIcon />
          </IconButton>
        ) : (
          <span />
        )}
      </div>

      {effort && levels.length > 1 ? (
        <div className="flex flex-col gap-1.5 px-1">
          <EffortSlider
            levels={levels}
            valueId={effort.valueId}
            onValueChange={onEffortChange}
            disabled={effort.disabledReason !== undefined}
          />
          {effort.disabledReason ? (
            <p className="text-center text-xs text-muted-foreground">{effort.disabledReason}</p>
          ) : null}
        </div>
      ) : null}

      {options.length > 0 ? (
        <div className="flex flex-col gap-3 pt-2">
          {options.map((option) => (
            <OptionRow key={option.id} option={option} onChange={(value) => onOptionChange(option.id, value)} />
          ))}
        </div>
      ) : null}
    </div>
  )
}

function FastToggle({ fast, onFastChange }: { fast: FastModeView; onFastChange: (enabled: boolean) => void }) {
  const disabled = fast.disabledReason !== undefined
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span className="inline-flex">
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label="Fast mode"
            aria-pressed={fast.enabled}
            disabled={disabled}
            onClick={() => onFastChange(!fast.enabled)}
            className="text-muted-foreground"
          >
            <FlashIcon className={cn(fast.enabled && '[&_path]:fill-current')} />
          </Button>
        </span>
      </TooltipTrigger>
      <TooltipContent side="top">
        {fast.disabledReason ?? (fast.enabled ? 'Fast mode is on' : 'Fast mode is off')}
      </TooltipContent>
    </Tooltip>
  )
}

function OptionRow({ option, onChange }: { option: SessionOptionView; onChange: (value: string | boolean) => void }) {
  const disabled = option.disabledReason !== undefined
  const labelId = `session-option-${option.id}`

  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center justify-between gap-3">
        <span id={labelId} className={cn('text-row', disabled && 'text-muted-foreground')}>
          {option.label}
        </span>
        {option.kind === 'select' ? (
          <ToggleGroup
            type="single"
            size="sm"
            value={option.valueId}
            disabled={disabled}
            aria-labelledby={labelId}
            onValueChange={(value) => {
              if (value) onChange(value)
            }}
          >
            {option.values.map((value) => (
              <ToggleGroupItem key={value.id} value={value.id}>
                {value.label}
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
        ) : (
          <Switch checked={option.value} disabled={disabled} aria-labelledby={labelId} onCheckedChange={onChange} />
        )}
      </div>
      {option.disabledReason ? <p className="text-xs text-muted-foreground">{option.disabledReason}</p> : null}
    </div>
  )
}
