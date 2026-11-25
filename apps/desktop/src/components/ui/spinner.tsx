import { LoaderCircleIcon } from './icons'
import type { ComponentProps } from 'react'
import { cn } from '@/lib/class-names'

/**
 * The one loading indicator. It takes the text color around it and the icon size of the
 * control it sits in; with reduced motion it stays still instead of spinning.
 */
function Spinner({ className, ...props }: ComponentProps<typeof LoaderCircleIcon>) {
  return (
    <LoaderCircleIcon
      data-slot="spinner"
      aria-hidden="true"
      // Width and height rather than `size-4`: a button sizes the icons that name no size of their own.
      className={cn('h-4 w-4 shrink-0 animate-spin motion-safe:will-change-transform motion-reduce:animate-none', className)}
      {...props}
    />
  )
}

/** A stationary dashed ring shared by the session state and its working line. */
function WorkingRing({ className, ...props }: ComponentProps<'svg'>) {
  return (
    <svg
      viewBox="0 0 12 12"
      data-slot="working-ring"
      aria-hidden="true"
      className={cn('block size-3 shrink-0 text-agent-working', className)}
      {...props}
    >
      <circle
        cx="6"
        cy="6"
        r="5"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        pathLength="60"
        strokeDasharray="6 4"
      />
    </svg>
  )
}

export { Spinner, WorkingRing }
