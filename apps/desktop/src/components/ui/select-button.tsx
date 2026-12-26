import * as React from "react"
import { cn } from "@/lib/class-names"
import { Button } from "./button"
import { ChevronDownMdIcon } from "./icons"

/**
 * The closed face of a choice: its current value and a chevron at the far edge, always one width,
 * so a column of choices lines up whatever each one says. It opens a DropdownMenu or a Popover.
 */
function SelectButton({ className, children, ...props }: Omit<React.ComponentProps<typeof Button>, "variant" | "size" | "asChild">) {
  return (
    <Button variant="outline" size="sm" className={cn("w-56 max-w-full justify-between font-normal", className)} {...props}>
      <span className="min-w-0 truncate">{children}</span>
      <ChevronDownMdIcon className="text-muted-foreground" />
    </Button>
  )
}

export { SelectButton }
