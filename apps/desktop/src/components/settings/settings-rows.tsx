import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { SelectButton } from '@/components/ui/select-button'
import { Switch } from '@/components/ui/switch'
import { useId, type ReactNode, type Ref } from 'react'
import { cn } from '@/lib/class-names'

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
    <section aria-label={title} className="flex scroll-mt-2 flex-col gap-2">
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
 * One setting: label and description on the left, its control at the right edge. A row is 52 px
 * at least, so every kind of row stands the same height. Build a row from `ChoiceRow` (one of a
 * few values) or `SwitchRow` (on or off); a row that acts holds `outline` buttons at `sm`.
 */
export function SettingsRow({
  label,
  description,
  descriptionId,
  disabled,
  align = 'center',
  children
}: {
  label: ReactNode
  description?: ReactNode
  descriptionId?: string
  disabled?: boolean
  /** `start` keeps the control beside the first line of a tall row. */
  align?: 'center' | 'start'
  children?: ReactNode
}) {
  return (
    <div
      className={cn(
        'flex min-h-13 flex-wrap gap-x-4 gap-y-2 px-4 py-3',
        align === 'start' ? 'items-start' : 'items-center',
        disabled && 'opacity-50'
      )}
    >
      <div className="flex min-w-0 basis-44 grow flex-col gap-0.5 wrap-anywhere">
        <div className="text-row text-foreground">{label}</div>
        {description ? (
          <div id={descriptionId} className="text-xs text-muted-foreground">
            {description}
          </div>
        ) : null}
      </div>
      {children ? <div className="ml-auto flex max-w-full shrink-0 items-center gap-2">{children}</div> : null}
    </div>
  )
}

/** A note under a group's rows: what happens when the setting cannot apply. */
export function SettingsNote({ children }: { children: ReactNode }) {
  return <p className="px-4 py-3 text-xs text-muted-foreground">{children}</p>
}

/** A setting that is on or off. */
export function SwitchRow({
  label,
  description,
  checked,
  disabled,
  dimmed = disabled,
  busy,
  onChange,
  children
}: {
  label: string
  description?: ReactNode
  checked: boolean
  disabled?: boolean
  /** Fades the whole row; a switch that only waits stays readable. */
  dimmed?: boolean
  busy?: boolean
  onChange: (checked: boolean) => void
  /** A mark before the switch, such as a pending icon. */
  children?: ReactNode
}) {
  const descriptionId = useId()
  return (
    <SettingsRow label={label} description={description} descriptionId={descriptionId} disabled={dimmed}>
      {children}
      <Switch
        aria-label={label}
        aria-describedby={description ? descriptionId : undefined}
        aria-busy={busy || undefined}
        checked={checked}
        disabled={disabled}
        onCheckedChange={onChange}
      />
    </SettingsRow>
  )
}

/** A setting with one of a few named values. Every choice in Settings is this menu, at one width. */
export function ChoiceRow<T extends string>({
  label,
  description,
  options,
  unavailable,
  placeholder = 'Choose',
  triggerRef,
  disabled,
  value,
  onChange
}: {
  label: string
  description?: ReactNode
  disabled?: boolean
  triggerRef?: Ref<HTMLButtonElement>
  options: Record<T, string>
  /** Options shown but not selectable. */
  unavailable?: T[]
  /** What the button says while `value` is null. */
  placeholder?: string
  value: T | null
  onChange: (value: T) => void
}) {
  const descriptionId = useId()
  const current = value === null ? placeholder : options[value]
  const keys = Object.keys(options) as T[]
  return (
    <SettingsRow label={label} description={description} descriptionId={descriptionId}>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <SelectButton
            ref={triggerRef}
            disabled={disabled}
            aria-label={`${label}, ${current}`}
            title={current}
            aria-describedby={description ? descriptionId : undefined}
          >
            {current}
          </SelectButton>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="min-w-56">
          <DropdownMenuRadioGroup
            value={value ?? undefined}
            onValueChange={(next) => {
              const key = keys.find((candidate) => candidate === next)
              // Choosing the current value again changes nothing.
              if (key !== undefined && key !== value) onChange(key)
            }}
          >
            {keys.map((key) => (
              <DropdownMenuRadioItem key={key} value={key} disabled={unavailable?.includes(key)}>
                {options[key]}
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuContent>
      </DropdownMenu>
    </SettingsRow>
  )
}
