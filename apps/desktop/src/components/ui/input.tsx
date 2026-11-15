import * as React from "react"
import { cn } from "@/lib/class-names"

/**
 * A text field. `plain` is a field set into a row or card that already frames it (the
 * question card's own answer): no edge of its own, and the frame shows its focus.
 */
function Input({
  className,
  type,
  variant = "default",
  ...props
}: React.ComponentProps<"input"> & { variant?: "default" | "plain" }) {
  return (
    <input
      type={type}
      data-slot="input"
      data-variant={variant}
      className={cn(
        "h-control-md w-full min-w-0 bg-transparent text-sm placeholder:text-muted-foreground disabled:pointer-events-none disabled:opacity-50",
        variant === "plain"
          ? "outline-none"
          : "rounded-md border border-input px-2.5 shadow-xs transition-control focus-field file:inline-flex file:h-control-xs file:border-0 file:bg-transparent file:text-sm file:font-medium file:text-foreground aria-invalid:border-destructive dark:bg-input/30",
        className
      )}
      {...props}
    />
  )
}

export { Input }
