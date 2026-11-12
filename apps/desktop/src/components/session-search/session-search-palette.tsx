import { useRef } from 'react'
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog'
import { SessionSearchPanel } from './session-search-panel'
import type { SessionSearchResultsView } from './session-search-view'

type SessionSearchPaletteProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  query: string
  onQueryChange: (query: string) => void
  results: SessionSearchResultsView
  onOpen: (sessionId: string, messageId?: string) => void
}

/** Session search as a centered palette, opened by ⌘K or the sidebar search pill. */
export function SessionSearchPalette({ open, onOpenChange, onOpen, ...panel }: SessionSearchPaletteProps) {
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
          if (opener.current?.isConnected) {
            event.preventDefault()
            opener.current.focus()
          }
        }}
      >
        <DialogTitle className="sr-only">Search sessions</DialogTitle>
        <DialogDescription className="sr-only">Find a session by its title or by a message in it.</DialogDescription>
        <SessionSearchPanel
          {...panel}
          onOpen={(sessionId, messageId) => {
            onOpen(sessionId, messageId)
            onOpenChange(false)
          }}
        />
      </DialogContent>
    </Dialog>
  )
}
