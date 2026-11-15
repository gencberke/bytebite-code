import type { ComponentProps } from 'react'
import { cn } from '@/lib/class-names'

/** One key of a shortcut, drawn as a keycap. */
function Kbd({ className, ...props }: ComponentProps<'kbd'>) {
  return (
    <kbd
      data-slot="kbd"
      className={cn(
        'inline-flex h-control-2xs min-w-control-2xs items-center justify-center rounded-xs border bg-muted px-1 font-sans text-2xs font-medium text-muted-foreground tabular-nums',
        className
      )}
      {...props}
    />
  )
}

export { Kbd }
