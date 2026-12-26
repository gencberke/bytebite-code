import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { ChevronDownMdIcon } from '@/components/ui/icons'
import type { ReactNode, Ref } from 'react'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { cn } from '@/lib/class-names'
import type { ChoiceView } from './settings-view'

/**
 * A titled group of settings rows in one inset well. `showTitle={false}` keeps the title as the
 * group's name but does not repeat it where the page title or the group's one row already says it.
 */
export function SettingsGroup({
  title,
  showTitle = true,
  description,
  action,
  children
}: {
  title: string
  showTitle?: boolean
  description?: string
  action?: ReactNode
  children: ReactNode
}) {
  return (
    <section aria-label={title} tabIndex={-1} className="focus-ring flex scroll-mt-2 flex-col gap-2 rounded-lg">
      {/* The title starts where the rows' text starts inside the well. */}
      {showTitle || description || action ? (
        <header className="flex flex-wrap items-end gap-3 px-4">
          <div className="flex min-w-0 basis-48 grow flex-col gap-0.5">
            {showTitle ? <h2 className="text-row font-medium text-foreground">{title}</h2> : null}
            {description ? <p className="text-xs text-muted-foreground">{description}</p> : null}
          </div>
          {action}
        </header>
      ) : null}
      <div className="surface-inset flex flex-col py-1">{children}</div>
    </section>
  )
}

/**
 * One setting: label and description on the left, its control on the right. A row is 52 px
 * at least, so a row with a switch and a row with a segmented choice stand the same height.
 */
export function SettingsRow({
  label,
  description,
  disabled,
  children
}: {
  label: ReactNode
  description?: ReactNode
  disabled?: boolean
  children?: ReactNode
}) {
  return (
    <div className={cn('flex min-h-13 flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3', disabled && 'opacity-50')}>
      <div className="flex min-w-0 basis-60 grow flex-col gap-0.5 wrap-anywhere">
        <div className="text-row text-foreground">{label}</div>
        {description ? <div className="text-xs text-muted-foreground">{description}</div> : null}
      </div>
      {children}
    </div>
  )
}

/** A note under a group's rows: what happens when the setting cannot apply. */
export function SettingsNote({ children }: { children: ReactNode }) {
  return <p className="px-4 py-3 text-xs text-muted-foreground">{children}</p>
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
  value: T | undefined
  choices: ChoiceView<T>[]
  onValueChange: (value: T) => void
  disabled?: boolean
}) {
  return (
    <ToggleGroup
      type="single"
      className="max-w-full flex-wrap"
      aria-label={label}
      value={value ?? ''}
      disabled={disabled}
      onValueChange={(next) => {
        const choice = choices.find((candidate) => candidate.value === next)
        if (choice) onValueChange(choice.value)
      }}
    >
      {choices.map((choice) => (
        <ToggleGroupItem key={choice.value} value={choice.value}>
          {choice.label}
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  )
}

export function ChoiceRow<T extends string>({
  label,
  description,
  options,
  triggerRef,
  disabled,
  value,
  onChange
}: {
  label: string
  description?: string
  disabled?: boolean
  triggerRef?: Ref<HTMLButtonElement>
  options: Record<T, string>
  value: T | null
  onChange: (value: T) => void
}) {
  const current = value === null ? 'Choose editor' : options[value]
  const keys = Object.keys(options) as T[]
  return (
    <SettingsRow label={label} description={description}>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button
            ref={triggerRef}
            disabled={disabled}
            variant="ghost"
            size="sm"
            className="ml-auto font-normal"
            aria-label={`${label}, ${current}`}
          >
            {current}
            <ChevronDownMdIcon className="text-muted-foreground" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuRadioGroup
            value={value ?? ''}
            onValueChange={(next) => {
              const key = keys.find((candidate) => candidate === next)
              if (key) onChange(key)
            }}
          >
            {keys.map((key) => (
              <DropdownMenuRadioItem key={key} value={key}>
                {options[key]}
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuContent>
      </DropdownMenu>
    </SettingsRow>
  )
}
