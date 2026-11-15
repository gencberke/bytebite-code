import { cva, type VariantProps } from 'class-variance-authority'
import type { ComponentProps } from 'react'
import { cn } from '@/lib/class-names'

const rowButtonVariants = cva(
  'flex w-full min-w-0 items-center gap-2 text-left disabled:pointer-events-none disabled:opacity-50',
  {
    variants: {
      variant: {
        /** A row in a list, a panel or a card: washes on hover and while current. */
        wash: 'rounded-md transition-control focus-ring-inset hover:bg-accent active:bg-accent-pressed data-[current=true]:bg-accent',
        /** A line of the conversation: only its text reacts, so the transcript stays calm. */
        quiet: 'rounded-md transition-control focus-ring-inset',
        /** A row on the sidebar surface (main.css, `sidebar-row`). */
        sidebar: 'sidebar-row',
        /** A row of a popover that reads as a menu: focus washes it, the way a menu highlights. */
        menu: 'menu-item hover:bg-accent active:bg-accent-pressed'
      }
    },
    defaultVariants: { variant: 'wash' }
  }
)

type RowButtonProps = ComponentProps<'button'> &
  VariantProps<typeof rowButtonVariants> & {
    /** The persistent current row of its list. */
    current?: boolean
  }

/**
 * A row that acts: a disclosure line, a file in a list, an option, a sidebar entry. Unlike
 * Button it fills its container and starts its content at the leading edge. The caller gives
 * it the height and padding its list uses; hover, pressed, current, focus and disabled come
 * from here.
 */
function RowButton({ className, variant, current, type = 'button', ...props }: RowButtonProps) {
  return (
    <button
      type={type}
      data-slot="row-button"
      data-current={current ? 'true' : undefined}
      className={cn(rowButtonVariants({ variant }), className)}
      {...props}
    />
  )
}

export { RowButton }
