import { useRef } from 'react'
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog'
import { SessionSearchPanel } from './session-search-panel'
import type { PaletteCommand } from './palette-commands'
import type { SessionSearchResultsView } from './session-search-view'

type SessionSearchPaletteProps = {
  missing?: boolean
  transferFocus?: () => boolean
  open: boolean
  onOpenChange: (open: boolean) => void
  query: string
  onQueryChange: (query: string) => void
  results: SessionSearchResultsView
  commands?: PaletteCommand[]
  onCommand?: (command: PaletteCommand) => void
  onOpen: (sessionId: string, messageId?: string, environmentId?: string) => void
}

/** Sessions, messages and the app's actions in one centered palette, opened by ⌘K or the sidebar search. */
export function SessionSearchPalette({
  open,
  onOpenChange,
  onOpen,
  transferFocus,
  ...panel
}: SessionSearchPaletteProps) {
  // A shortcut can open this controlled dialog without a DialogTrigger.
  const opener = useRef<HTMLElement | null>(null)
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        showCloseButton={false}
        className="top-24 translate-y-0 gap-0 overflow-hidden bg-popover p-0 sm:max-w-xl"
        onOpenAutoFocus={() => {
          opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null
        }}
        onCloseAutoFocus={(event) => {
          if (transferFocus?.()) {
            event.preventDefault()
            return
          }
          if (opener.current?.isConnected) {
            event.preventDefault()
            opener.current.focus({ preventScroll: true })
          }
        }}
      >
        <DialogTitle className="sr-only">Search and actions</DialogTitle>
        <DialogDescription className="sr-only">
          Find a session by its title or by a message in it, or run an action.
        </DialogDescription>
        <SessionSearchPanel {...panel} onOpen={onOpen} />
      </DialogContent>
    </Dialog>
  )
}
