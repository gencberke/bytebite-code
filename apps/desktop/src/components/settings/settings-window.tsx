import type { ReactNode } from 'react'
import { Dialog, DialogContent, DialogTitle } from '@/components/ui/dialog'
import { cn } from '@/lib/class-names'

/**
 * Settings as a window over the app (D-59): the app stays visible, blurred behind the overlay, so
 * every appearance change shows at once. Esc and the overlay close it and focus stays inside.
 * The page inside focuses its own title, so the close button's tooltip does not open on entry.
 * A page that is its own card (`FloatingSettingsPage`) gets no second edge, shadow or clip.
 */
export function SettingsWindow({
  onClose,
  card = false,
  children
}: {
  onClose: () => void
  /** The page draws its own card: the window adds no edge or shadow and leaves its shadow uncut. */
  card?: boolean
  children: ReactNode
}) {
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent
        showCloseButton={false}
        aria-describedby={undefined}
        onOpenAutoFocus={(event) => event.preventDefault()}
        // The width replaces the dialog's full width, which would otherwise win over the utility.
        // `flex` replaces the dialog's grid: a grid track grows to the page's longest unbroken
        // line (a provider's executable path), pushing the page past the window's clipped edge.
        className={cn(
          'settings-window flex w-(--settings-window-width) max-w-none gap-0 bg-transparent p-0 sm:max-w-none',
          card ? 'rounded-none border-0 shadow-none' : 'overflow-hidden'
        )}
      >
        <DialogTitle className="sr-only">Settings</DialogTitle>
        {children}
      </DialogContent>
    </Dialog>
  )
}
