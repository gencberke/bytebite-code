import { ClockIcon, type IconProps } from './icons'
import { cn } from '@/lib/class-names'

/** Static wait mark. The surrounding control or status names the pending operation. */
export function PendingIcon({ className, ...props }: IconProps) {
  return (
    <ClockIcon data-slot="pending-icon" aria-hidden="true" className={cn('h-4 w-4 shrink-0', className)} {...props} />
  )
}
