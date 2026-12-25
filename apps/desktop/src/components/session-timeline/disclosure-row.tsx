import { ChevronRightMdIcon } from '@/components/ui/icons'
import { useId, type ReactNode } from 'react'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'

type DisclosureRowProps = {
  expanded: boolean
  onToggle: () => void
  icon?: ReactNode
  children: ReactNode
  trailing?: ReactNode
  className?: string
  /** Hug the label with the chevron beside it, as a heading line does, instead of filling the row. */
  inline?: boolean
  /**
   * The label holds a control of its own (a file link). The toggle then lies under the row's
   * text instead of around it, so no control nests in another, and the row's text names it.
   */
  nested?: boolean
}

const rowText = 'min-h-control-sm select-none px-1 text-sm text-chat-foreground-faint hover:text-chat-foreground'

function Chevron({ expanded }: { expanded: boolean }) {
  return (
    <ChevronRightMdIcon
      aria-hidden="true"
      className={cn(
        'size-3.5 shrink-0 transition motion-reduce:transition-none',
        expanded && 'rotate-90',
        !expanded &&
          'can-hover:opacity-0 can-hover:group-hover/disclosure:opacity-100 can-hover:group-focus-visible/disclosure:opacity-100 can-hover:group-has-focus-visible/disclosure:opacity-100'
      )}
    />
  )
}

/** A one-line transcript row that opens and closes the content below it. */
export function DisclosureRow({
  expanded,
  onToggle,
  icon,
  children,
  trailing,
  className,
  inline = false,
  nested = false
}: DisclosureRowProps) {
  const labelId = useId()
  // The icon sits 4px from its label, so the label starts at 24px, where content opened under it aligns.
  const label = (
    <span className={cn('flex min-w-0 items-center gap-1', !inline && 'flex-1')}>
      {icon && <span className="flex size-4 shrink-0 items-center justify-center">{icon}</span>}
      <span className={cn('flex min-w-0 items-center gap-2', !inline && 'flex-1')}>{children}</span>
    </span>
  )

  if (nested) {
    return (
      <div className={cn('group/disclosure relative flex min-w-0 items-center gap-2', rowText, className)}>
        <RowButton
          variant="quiet"
          aria-expanded={expanded}
          aria-labelledby={labelId}
          onClick={onToggle}
          className="absolute inset-0"
        />
        {/* Above the toggle and transparent to the pointer, except for the label's own control. */}
        <span id={labelId} className="pointer-events-none relative flex min-w-0 flex-1 items-center gap-2">
          {label}
          {trailing}
        </span>
        <Chevron expanded={expanded} />
      </div>
    )
  }

  return (
    <RowButton
      // A line of the conversation: its text and chevron answer the pointer, with no wash.
      variant="quiet"
      aria-expanded={expanded}
      onClick={onToggle}
      className={cn('group/disclosure', rowText, inline && 'w-auto max-w-full self-start', className)}
    >
      {label}
      {trailing}
      <Chevron expanded={expanded} />
    </RowButton>
  )
}
