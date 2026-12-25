import { createContext, useContext, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { CaptionCloseIcon, CaptionMaximizeIcon, CaptionMinimizeIcon, CaptionRestoreIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'

export type WindowControlsView = {
  maximized: boolean
  /** The window has focus. Without it the glyphs dim, as every Windows caption does. */
  active: boolean
  /**
   * The system reports the pointer over Maximize instead of the page, because Snap layouts need
   * the button to be a native hit target. The host passes its hover and press back here.
   */
  maximizeState?: 'hover' | 'pressed'
}

type WindowControlsProps = {
  view: WindowControlsView
  onMinimize: () => void
  onToggleMaximize: () => void
  onClose: () => void
  className?: string
}

const caption = 'h-bar w-11 rounded-none focus-ring-inset motion-safe:active:scale-100'

/**
 * Minimize, Maximize and Close where Windows draws no title bar of its own: at the window's top
 * right corner, flush with its edges, as tall as the top rows. They belong to the window, not to a
 * screen, so the root draws them once, above every dialog, and the first run has them too.
 * They have no tooltips: Snap layouts open from Maximize, and the shapes are the system's.
 */
export function WindowControls({ view, onMinimize, onToggleMaximize, onClose, className }: WindowControlsProps) {
  const { maximized, active, maximizeState } = view
  return (
    <div
      role="group"
      aria-label="Window"
      data-slot="window-controls"
      className={cn(
        // ui-check-ignore layer: the window can close and move while a dialog covers the app
        'pointer-events-auto fixed top-0 right-0 z-60 flex select-none',
        active ? 'text-foreground' : 'text-muted-foreground',
        className
      )}
    >
      <Button variant="ghost" aria-label="Minimize" onClick={onMinimize} className={caption}>
        <CaptionMinimizeIcon className="size-2.5" />
      </Button>
      <Button
        variant="ghost"
        aria-label={maximized ? 'Restore' : 'Maximize'}
        data-window-maximize
        onClick={onToggleMaximize}
        className={cn(
          caption,
          maximizeState === 'hover' && 'bg-accent',
          maximizeState === 'pressed' && 'bg-accent-pressed'
        )}
      >
        {maximized ? <CaptionRestoreIcon className="size-2.5" /> : <CaptionMaximizeIcon className="size-2.5" />}
      </Button>
      <Button
        variant="ghost"
        aria-label="Close window"
        onClick={onClose}
        className={cn(
          caption,
          'hover:bg-destructive hover:text-destructive-foreground active:bg-destructive/80 active:text-destructive-foreground'
        )}
      >
        <CaptionCloseIcon className="size-2.5" />
      </Button>
    </div>
  )
}

/** Whether the window controls lie over the top right corner of this part of the window. */
const UnderWindowControls = createContext(false)

/** The root sets this where it draws `WindowControls`; the shell then narrows it to one top row. */
export function WindowControlsArea({ covered, children }: { covered: boolean; children: ReactNode }) {
  return <UnderWindowControls.Provider value={covered}>{children}</UnderWindowControls.Provider>
}

export const useUnderWindowControls = () => useContext(UnderWindowControls)

/** The width of `WindowControlsRoom` (w-32), for a layout that must know whether its row can spare it. */
export const WINDOW_CONTROLS_ROOM = 128

/** The end of a top row: room for the window controls when they lie over it, and nothing otherwise. */
export function WindowControlsRoom() {
  return useUnderWindowControls() ? (
    <span aria-hidden="true" data-tauri-drag-region className="w-32 shrink-0 self-stretch" />
  ) : null
}
