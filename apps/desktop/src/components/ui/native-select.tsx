import * as React from "react"
import { ChevronDownMdIcon } from './icons'
import { cn } from "@/lib/class-names"

/**
 * The platform's own select with the field's look. Its menu is the system's, so keyboard and
 * screen reader behavior come for free. For a short list of plain values in a form; a choice
 * that needs icons, descriptions or search is a DropdownMenu or a Command list.
 */
function NativeSelect({ className, children, ...props }: React.ComponentProps<"select">) {
  return (
    <span
      data-slot="native-select"
      className={cn("relative flex w-full min-w-0 has-[:disabled]:opacity-50", className)}
    >
      <select
        className="h-control-md w-full min-w-0 appearance-none truncate rounded-md border border-input bg-transparent pr-8 pl-3 text-row shadow-xs transition-control focus-field disabled:pointer-events-none dark:bg-input/30"
        {...props}
      >
        {children}
      </select>
      <ChevronDownMdIcon
        aria-hidden="true"
        className="pointer-events-none absolute top-1/2 right-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
      />
    </span>
  )
}

export { NativeSelect }
