import { ChevronRight } from 'lucide-react'
import type { ReactNode } from 'react'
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
    <button
      type="button"
      aria-expanded={expanded}
      onClick={onToggle}
      className={cn(
        'group/disclosure flex min-h-6.5 w-full min-w-0 items-center gap-2 rounded-md px-1 text-left text-sm',
        'text-chat-foreground-faint hover:bg-accent/20 hover:text-chat-foreground',
        'focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none focus-visible:ring-inset',
        className
      )}
    >
      {icon && <span className="flex size-4 shrink-0 items-center justify-center">{icon}</span>}
      <span className="flex min-w-0 flex-1 items-center gap-2">{children}</span>
      {trailing}
      <ChevronRight
        aria-hidden="true"
        className={cn(
          'size-3.5 shrink-0 transition-transform motion-reduce:transition-none',
          expanded && 'rotate-90',
          !expanded && 'can-hover:opacity-0 can-hover:group-hover/disclosure:opacity-100 can-hover:group-focus-visible/disclosure:opacity-100'
        )}
      />
    </button>
  )
}
