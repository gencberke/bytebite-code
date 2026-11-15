import * as React from "react"
import { cn } from "@/lib/class-names"
import { Tooltip as TooltipPrimitive } from "radix-ui"

function TooltipProvider({
  delayDuration = 600,
  ...props
}: React.ComponentProps<typeof TooltipPrimitive.Provider>) {
  return (
    <TooltipPrimitive.Provider
      data-slot="tooltip-provider"
      delayDuration={delayDuration}
      {...props}
    />
  )
}

function Tooltip({
  ...props
}: React.ComponentProps<typeof TooltipPrimitive.Root>) {
  return <TooltipPrimitive.Root data-slot="tooltip" {...props} />
}

function TooltipTrigger({
  onFocus,
  ...props
}: React.ComponentProps<typeof TooltipPrimitive.Trigger>) {
  return (
    <TooltipPrimitive.Trigger
      data-slot="tooltip-trigger"
      // Radix opens on every focus. Focus the app moved here (a closing menu, a page that
      // opens focused) names nothing the reader asked about, so only keyboard focus opens it.
      onFocus={(event) => {
        onFocus?.(event)
        if (!event.currentTarget.matches(":focus-visible")) event.preventDefault()
      }}
      {...props}
    />
  )
}

function TooltipContent({
  className,
  sideOffset = 6,
  children,
  ...props
}: React.ComponentProps<typeof TooltipPrimitive.Content>) {
  return (
    <TooltipPrimitive.Portal>
      <TooltipPrimitive.Content
        data-slot="tooltip-content"
        sideOffset={sideOffset}
        className={cn(
          // No arrow: the gap and the shared arrival already tie the label to its control.
          "floating-motion z-50 w-fit rounded-md bg-foreground px-2 py-1 text-xs text-balance text-background shadow-floating",
          className
        )}
        {...props}
      >
        {children}
      </TooltipPrimitive.Content>
    </TooltipPrimitive.Portal>
  )
}

/** What follows a tooltip's label, such as the shortcut that does the same: present, but quieter. */
function TooltipHint({ className, ...props }: React.ComponentProps<"span">) {
  return <span data-slot="tooltip-hint" className={cn("ml-2 opacity-50", className)} {...props} />
}

export { Tooltip, TooltipTrigger, TooltipContent, TooltipHint, TooltipProvider }
