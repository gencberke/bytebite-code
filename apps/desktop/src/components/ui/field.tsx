import * as React from "react"
import { cn } from "@/lib/class-names"

/**
 * A form control under its label: one label size and one gap for every form. Clicking the
 * label focuses the control; the control keeps its own accessible name.
 */
function Field({
  label,
  className,
  children,
  ...props
}: Omit<React.ComponentProps<"label">, "children"> & { label: React.ReactNode; children: React.ReactNode }) {
  return (
    <label data-slot="field" className={cn("flex min-w-0 flex-col gap-1.5", className)} {...props}>
      <span className="text-xs font-medium text-foreground">{label}</span>
      {children}
    </label>
  )
}

export { Field }
