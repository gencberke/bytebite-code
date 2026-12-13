import type { ReactNode } from 'react'
import { Dialog, DialogContent, DialogTitle } from '@/components/ui/dialog'

/**
 * Settings as a window over the app (D-59): the app stays visible, blurred behind the overlay, so
 * every appearance change shows at once. Esc and the overlay close it and focus stays inside.
 * The page inside focuses its own title, so the close button's tooltip does not open on entry.
 */
export function SettingsWindow({ onClose, children }: { onClose: () => void; children: ReactNode }) {
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent
        showCloseButton={false}
        aria-describedby={undefined}
        // Radix checks Escape during document capture, before a field can revert its edit.
        onEscapeKeyDown={(event) => {
          if (event.target instanceof HTMLInputElement && event.target.hasAttribute('data-revert-on-escape'))
            event.preventDefault()
        }}
        onOpenAutoFocus={(event) => event.preventDefault()}
        // The width replaces the dialog's full width, which would otherwise win over the utility.
        // `flex` replaces the dialog's grid: a grid track grows to the page's longest unbroken
        // line (a provider's executable path), pushing the page past the window's clipped edge.
        className="settings-window flex w-(--settings-window-width) max-w-none gap-0 overflow-hidden bg-transparent p-0 sm:max-w-none"
      >
        <DialogTitle className="sr-only">Settings</DialogTitle>
        {children}
      </DialogContent>
    </Dialog>
  )
}
