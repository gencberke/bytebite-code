// Pending (GEN-73): the composer's choice to compact a stale Session before sending, in the two
// variants the owner compares (docs/specs/idle-compaction.md, "What is visible"). Nothing here is
// wired; the engine decides staleness and the Session summary carries the token count.
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'

export type CompactChoice = 'compact' | 'keep'

/** A stale Session over the floor: its context, formatted ("245k"), and the user's choice. */
export type CompactChoiceView = {
  tokensLabel: string
  choice: CompactChoice
}

/** Send's name and tooltip while Compact is chosen (T3 Code's wording); Keep leaves Send as it is. */
export function compactSendLabel(view: CompactChoiceView) {
  return view.choice === 'compact'
    ? { name: 'Compact and send', hint: `Summarize ${view.tokensLabel} tokens of history, then send` }
    : undefined
}

const options = (view: CompactChoiceView) =>
  [
    { value: 'compact', label: 'Compact', description: `Summarize ${view.tokensLabel} tokens of history, then send` },
    { value: 'keep', label: 'Keep', description: 'Send with the full history' }
  ] as const

type CompactChoiceProps = {
  view: CompactChoiceView
  onChoiceChange: (choice: CompactChoice) => void
}

/**
 * Variant A (recommended): a chip on the foot's track, "Compact 245k" or "Keep 245k", that opens
 * the choice as the work mode and model chips open theirs. It has no glyph, so when the track runs
 * out of room and the other chips drop to theirs, its label stays: what Send will do stays
 * visible. It sits last on the track, in a slot of its own.
 */
export function CompactChoiceChip({
  view,
  onChoiceChange,
  defaultOpen
}: CompactChoiceProps & {
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}) {
  const label = `${view.choice === 'compact' ? 'Compact' : 'Keep'} ${view.tokensLabel}`
  return (
    <DropdownMenu modal={false} defaultOpen={defaultOpen}>
      <DropdownMenuTrigger asChild>
        {/* No icon: the label is the chip's first child, so a narrow track keeps it (main.css). */}
        <Button variant="ghost" size="xs" aria-label={`History before sending: ${label}`}>
          <span>{label}</span>
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        side="top"
        align="start"
        className="w-72"
        onFocusOutside={defaultOpen ? stayOpen : undefined}
      >
        <DropdownMenuLabel>Before sending</DropdownMenuLabel>
        <DropdownMenuRadioGroup value={view.choice} onValueChange={(value) => onChoiceChange(value as CompactChoice)}>
          {options(view).map((option) => (
            <DropdownMenuRadioItem key={option.value} value={option.value} className="py-1.5">
              <span className="flex flex-col">
                <span>{option.label}</span>
                <span className="text-xs text-muted-foreground">{option.description}</span>
              </span>
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

const stayOpen = (event: Event) => event.preventDefault()

/**
 * Variant B: a line opening the draft's column that says how much history there is and shows
 * both choices as a segmented control (arrow keys move between them, and focus shows each one's
 * tooltip), so the choice is visible
 * before Send without opening anything. It wraps on a narrow composer.
 */
export function CompactChoiceLine({ view, onChoiceChange }: CompactChoiceProps) {
  return (
    <div data-slot="compact-choice" className="flex flex-wrap items-center gap-x-2 gap-y-1 px-1 pt-1.5 text-xs">
      <span className="text-chat-foreground-faint">{view.tokensLabel} tokens of history</span>
      <ToggleGroup
        type="single"
        size="sm"
        aria-label="History before sending"
        value={view.choice}
        onValueChange={(value) => {
          if (value) onChoiceChange(value as CompactChoice)
        }}
      >
        {options(view).map((option) => (
          <Tooltip key={option.value}>
            <TooltipTrigger asChild>
              <ToggleGroupItem value={option.value}>{option.label}</ToggleGroupItem>
            </TooltipTrigger>
            <TooltipContent side="top">{option.description}</TooltipContent>
          </Tooltip>
        ))}
      </ToggleGroup>
    </div>
  )
}
