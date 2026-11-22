import { LoaderCircle } from 'lucide-react'
import type { ComponentProps } from 'react'
import { cn } from '@/lib/class-names'

/**
 * The one loading indicator. It takes the text color around it and the icon size of the
 * control it sits in; with reduced motion it stays still instead of spinning.
 */
function Spinner({ className, ...props }: ComponentProps<typeof LoaderCircle>) {
  return (
    <LoaderCircle
      data-slot="spinner"
      aria-hidden="true"
      // Width and height rather than `size-4`: a button sizes the icons that name no size of their own.
      className={cn('h-4 w-4 shrink-0 animate-spin motion-safe:will-change-transform motion-reduce:animate-none', className)}
      {...props}
    />
  )
}

/** The ring that marks an agent at work: a session's state, the count in the status bar. */
function WorkingRing({ className, ...props }: ComponentProps<'span'>) {
  return (
    <span
      data-slot="working-ring"
      aria-hidden="true"
      className={cn(
        'block size-3 shrink-0 animate-spin rounded-full border-2 border-agent-working border-t-transparent motion-safe:will-change-transform motion-reduce:animate-none',
        className
      )}
      {...props}
    />
  )
}

export { Spinner, WorkingRing }
