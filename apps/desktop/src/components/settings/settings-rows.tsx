import type { ReactNode } from 'react'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { cn } from '@/lib/class-names'
import type { ChoiceView } from './settings-view'

/** A titled group of settings rows in one card. */
export function SettingsGroup({ title, description, action, children }: { title: string; description?: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section aria-label={title} className="flex flex-col gap-2">
      <header className="flex items-end gap-3 px-1">
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <h2 className="text-sm font-semibold text-foreground">{title}</h2>
          {description ? <p className="text-xs text-muted-foreground">{description}</p> : null}
        </div>
        {action}
      </header>
      <div className="flex flex-col divide-y rounded-xl border bg-card">{children}</div>
    </section>
  )
}

/** One setting: label and description on the left, its control on the right. */
export function SettingsRow({ label, description, disabled, children }: { label: ReactNode; description?: ReactNode; disabled?: boolean; children?: ReactNode }) {
  return (
    <div className={cn('flex min-h-11 items-center gap-6 px-4 py-3', disabled && 'opacity-50')}>
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <div className="text-sm text-foreground">{label}</div>
        {description ? <div className="text-xs text-muted-foreground">{description}</div> : null}
      </div>
      {children}
    </div>
  )
}

/** A segmented choice for a setting with a few named values. */
export function SettingsChoice<T extends string>({
  label,
  value,
  choices,
  onValueChange,
  disabled
}: {
  label: string
  value: T
  choices: ChoiceView<T>[]
  onValueChange: (value: T) => void
  disabled?: boolean
}) {
  return (
    <ToggleGroup
      type="single"
      variant="outline"
      size="sm"
      aria-label={label}
      value={value}
      disabled={disabled}
      onValueChange={(next) => {
        const choice = choices.find((candidate) => candidate.value === next)
        if (choice) onValueChange(choice.value)
      }}
    >
      {choices.map((choice) => (
        <ToggleGroupItem key={choice.value} value={choice.value} className="h-7 px-2.5 text-xs">
          {choice.label}
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  )
}
