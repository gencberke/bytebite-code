import type { ComponentProps } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/class-names'

/** A control in the status bar: the 20 px step, in the bar's own small text. */
export function StatusBarSegment({ className, ...props }: ComponentProps<typeof Button>) {
  return (
    <Button
      variant="ghost"
      size="2xs"
      className={cn('px-1 text-2xs font-normal whitespace-nowrap tabular-nums hover:text-sidebar-foreground', className)}
      {...props}
    />
  )
}
