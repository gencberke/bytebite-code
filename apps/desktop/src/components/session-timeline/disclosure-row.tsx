import { ChevronRight } from 'lucide-react'
import type { ReactNode } from 'react'
import { RowButton } from '@/components/ui/row-button'
import { cn } from '@/lib/class-names'

type DisclosureRowProps = {
  expanded: boolean
  onToggle: () => void
  icon?: ReactNode
  children: ReactNode
  trailing?: ReactNode
  className?: string
}

/** A one-line, full-width transcript row that opens and closes the content below it. */
export function DisclosureRow({ expanded, onToggle, icon, children, trailing, className }: DisclosureRowProps) {
  return (
    <RowButton
      // A line of the conversation: its text and chevron answer the pointer, with no wash.
      variant="quiet"
      aria-expanded={expanded}
      onClick={onToggle}
      className={cn(
        'group/disclosure min-h-control-sm px-1 text-sm text-chat-foreground-faint hover:text-chat-foreground',
        className
      )}
    >
      {/* The icon sits 4px from its label, so the label starts at 24px, where content opened under it aligns. */}
      <span className="flex min-w-0 flex-1 items-center gap-1">
        {icon && <span className="flex size-4 shrink-0 items-center justify-center">{icon}</span>}
        <span className="flex min-w-0 flex-1 items-center gap-2">{children}</span>
      </span>
      {trailing}
      <ChevronRight
        aria-hidden="true"
        className={cn(
          'size-3.5 shrink-0 transition motion-reduce:transition-none',
          expanded && 'rotate-90',
          !expanded && 'can-hover:opacity-0 can-hover:group-hover/disclosure:opacity-100 can-hover:group-focus-visible/disclosure:opacity-100'
        )}
      />
    </RowButton>
  )
}
