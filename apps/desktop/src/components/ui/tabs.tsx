import * as React from 'react'
import { Tabs as TabsPrimitive } from 'radix-ui'
import { cn } from '@/lib/class-names'

/**
 * Tabs over one area (WAI-ARIA tabs, from Radix): the arrow keys move between tabs and
 * choose them, Home and End reach the ends, and Tab leaves the list for the shown panel.
 * Pending design (GEN-250): the side panel's tab strip is its first use.
 */
function Tabs({ className, ...props }: React.ComponentProps<typeof TabsPrimitive.Root>) {
  return <TabsPrimitive.Root data-slot="tabs" className={cn('flex min-h-0 flex-col', className)} {...props} />
}

/** The strip of tabs. It sits in a header bar, so its tabs take the `sm` control step. */
function TabsList({ className, ...props }: React.ComponentProps<typeof TabsPrimitive.List>) {
  return (
    <TabsPrimitive.List
      data-slot="tabs-list"
      className={cn('flex min-w-0 items-center gap-0.5', className)}
      {...props}
    />
  )
}

/**
 * One tab: quiet until hovered; the shown tab carries the current wash and full-strength text.
 * It is styled from `aria-selected`, since a tooltip around it sets its own `data-state`.
 */
function TabsTrigger({ className, ...props }: React.ComponentProps<typeof TabsPrimitive.Trigger>) {
  return (
    <TabsPrimitive.Trigger
      data-slot="tabs-trigger"
      className={cn(
        "inline-flex h-control-sm min-w-0 shrink-0 items-center gap-1.5 rounded-md px-2 text-row whitespace-nowrap text-muted-foreground transition-control focus-ring hover:bg-accent hover:text-foreground active:bg-accent-pressed disabled:pointer-events-none disabled:opacity-50 aria-selected:bg-accent aria-selected:text-foreground [&_svg:not([class*='size-'])]:size-4 [&_svg]:shrink-0",
        className
      )}
      {...props}
    />
  )
}

function TabsContent({ className, ...props }: React.ComponentProps<typeof TabsPrimitive.Content>) {
  return (
    <TabsPrimitive.Content
      data-slot="tabs-content"
      className={cn('flex min-h-0 flex-1 flex-col focus-ring-inset data-[state=inactive]:hidden', className)}
      {...props}
    />
  )
}

export { Tabs, TabsList, TabsTrigger, TabsContent }
