import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'

export type ChoiceView<T extends string> = { value: T; label: string }

/** The first run's segmented choice: the few values stay in view beside each other. */
export function OnboardingChoice<T extends string>({
  label,
  value,
  choices,
  onValueChange
}: {
  label: string
  value: T | undefined
  choices: ChoiceView<T>[]
  onValueChange: (value: T) => void
}) {
  return (
    <ToggleGroup
      type="single"
      className="max-w-full flex-wrap"
      aria-label={label}
      value={value ?? ''}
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
