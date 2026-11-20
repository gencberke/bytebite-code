import * as React from "react"
import { cn } from "@/lib/class-names"
import { ToggleGroup as ToggleGroupPrimitive } from "radix-ui"

type Size = "sm" | "default"

const ToggleGroupContext = React.createContext<Size>("default")

/**
 * A segmented control: a quiet track with the chosen segment lifted off it, so the current
 * choice reads at a glance. The default is 28 px; `sm` is 24 px, for a popover or a dense row.
 */
function ToggleGroup({
  className,
  size = "default",
  children,
  ...props
}: React.ComponentProps<typeof ToggleGroupPrimitive.Root> & {
  size?: Size
}) {
  return (
    <ToggleGroupPrimitive.Root
      data-slot="toggle-group"
      data-size={size}
      className={cn(
        // It holds rounded-md items, so it takes the next radius step (STYLEGUIDE, Radius and elevation).
        // Its track is a translucent tint, so it stays a step above any surface, a settings well included.
        "inline-flex w-fit items-center gap-0.5 rounded-lg bg-inset p-0.5",
        className
      )}
      {...props}
    >
      <ToggleGroupContext.Provider value={size}>
        {children}
      </ToggleGroupContext.Provider>
    </ToggleGroupPrimitive.Root>
  )
}

function ToggleGroupItem({
  className,
  children,
  ...props
}: React.ComponentProps<typeof ToggleGroupPrimitive.Item>) {
  const size = React.useContext(ToggleGroupContext)

  return (
    <ToggleGroupPrimitive.Item
      data-slot="toggle-group-item"
      data-size={size}
      className={cn(
        "inline-flex min-w-0 shrink-0 items-center justify-center gap-1.5 rounded-md text-xs font-medium whitespace-nowrap text-muted-foreground select-none transition-control focus-ring hover:text-foreground disabled:pointer-events-none disabled:opacity-50 border border-transparent data-[state=on]:border-border data-[state=on]:bg-background data-[state=on]:text-foreground data-[state=on]:shadow-xs dark:data-[state=on]:bg-accent-pressed [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-3.5",
        size === "sm" ? "h-control-2xs px-2" : "h-control-xs px-3",
        className
      )}
      {...props}
    >
      {children}
    </ToggleGroupPrimitive.Item>
  )
}

export { ToggleGroup, ToggleGroupItem }
