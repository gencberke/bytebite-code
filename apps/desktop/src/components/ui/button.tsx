import * as React from "react"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "@/lib/class-names"
import { Slot } from "radix-ui"

/**
 * Sizes are the control heights of the system (STYLEGUIDE, Controls): `2xs` 20 px inside a line
 * of text or the status bar, `xs` 24 px inside dense rows, `sm` 28 px in toolbars and headers,
 * `default` 32 px for standalone actions, `lg` 36 px for the one prominent action of a surface.
 * Each size sets its own text and icon size, so a caller never sizes an icon by hand.
 */
const buttonVariants = cva(
  "inline-flex shrink-0 items-center justify-center rounded-md font-medium whitespace-nowrap select-none transition-control focus-ring motion-safe:active:scale-97 disabled:pointer-events-none disabled:opacity-50 aria-invalid:border-destructive [&_svg]:pointer-events-none [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        default: "bg-primary text-primary-foreground hover:bg-primary/90 active:bg-primary/80",
        destructive:
          "bg-destructive text-destructive-foreground hover:bg-destructive/90 active:bg-destructive/80",
        // A trigger stays washed while the menu or popover it opened is showing.
        outline:
          "border bg-background shadow-xs hover:bg-accent active:bg-accent-pressed data-[state=open]:bg-accent dark:border-input dark:bg-input/30 [&[aria-haspopup][aria-expanded=true]]:bg-accent",
        secondary:
          "bg-secondary text-secondary-foreground hover:bg-secondary-hover active:bg-secondary-hover",
        ghost:
          "hover:bg-accent active:bg-accent-pressed aria-pressed:bg-accent aria-pressed:text-foreground data-[current=true]:bg-accent data-[current=true]:text-foreground data-[state=open]:bg-accent [&[aria-haspopup][aria-expanded=true]]:bg-accent",
        link: "text-primary underline-offset-4 hover:underline motion-safe:active:scale-100",
      },
      size: {
        "2xs": "h-control-2xs gap-1 rounded-sm px-1.5 text-xs [&_svg:not([class*='size-'])]:size-3",
        xs: "h-control-xs gap-1 rounded-sm px-2 text-xs has-[>svg]:px-1.5 [&_svg:not([class*='size-'])]:size-3.5",
        sm: "h-control-sm gap-1.5 px-2.5 text-row has-[>svg]:px-2 [&_svg:not([class*='size-'])]:size-4",
        default: "h-control-md gap-1.5 px-3 text-sm has-[>svg]:px-2.5 [&_svg:not([class*='size-'])]:size-4",
        lg: "h-control-lg gap-2 px-4 text-sm has-[>svg]:px-3 [&_svg:not([class*='size-'])]:size-4",
        "icon-2xs": "size-control-2xs rounded-sm [&_svg:not([class*='size-'])]:size-3.5",
        "icon-xs": "size-control-xs rounded-sm [&_svg:not([class*='size-'])]:size-3.5",
        "icon-sm": "size-control-sm [&_svg:not([class*='size-'])]:size-4",
        icon: "size-control-md [&_svg:not([class*='size-'])]:size-4",
        "icon-lg": "size-control-lg [&_svg:not([class*='size-'])]:size-4",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

function Button({
  className,
  variant = "default",
  size = "default",
  asChild = false,
  type,
  ...props
}: React.ComponentProps<"button"> &
  VariantProps<typeof buttonVariants> & {
    asChild?: boolean
  }) {
  const Comp = asChild ? Slot.Root : "button"

  return (
    <Comp
      data-slot="button"
      data-variant={variant}
      data-size={size}
      // A button inside a form must not submit it unless it says so.
      type={asChild ? type : (type ?? "button")}
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    />
  )
}

export { Button, buttonVariants }
