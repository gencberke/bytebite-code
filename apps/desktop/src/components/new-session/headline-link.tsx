// Design (pending proposal, GEN-290 step 2; not approved, not wired into the app): the words of
// New session's headline that open a picker in the floating layout.
import type { ComponentProps } from 'react'
import { cn } from '@/lib/class-names'

/**
 * A word of New session's headline that opens a picker: the Project's name or the branch. It keeps
 * the headline's own size, weight and ink, underlined in the faint ink the transcript's file names
 * use, and the underline darkens on hover and while its picker is open. A long name ends in an
 * ellipsis; the title carries the whole of it. Use it as the picker's trigger (`asChild`).
 */
export function HeadlineLink({ className, ...props }: ComponentProps<'button'>) {
  return (
    // ui-check-ignore raw-button: a word inside the headline keeps the line's text shape, which no control shape does
    <button
      type="button"
      {...props}
      className={cn(
        'inline-block max-w-56 cursor-pointer truncate rounded-xs align-bottom underline decoration-chat-foreground-faint decoration-1 underline-offset-5 transition-control focus-ring hover:decoration-current data-[state=open]:decoration-current',
        className
      )}
    />
  )
}
