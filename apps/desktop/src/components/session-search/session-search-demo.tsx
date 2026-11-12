// Fixture support: the palette over the sample search.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { useShortcuts } from '@/lib/use-shortcuts'
import { SessionSearchPalette } from './session-search-palette'
import { SessionSearchPanel } from './session-search-panel'
import { searchSamples } from './session-search-samples'

/** The panel alone, framed like the palette, so several states fit on one page. */
export function SessionSearchPanelDemo({ initialQuery = '' }: { initialQuery?: string }) {
  const [query, setQuery] = useState(initialQuery)
  const [opened, setOpened] = useState<string>()
  return (
    <div className="flex flex-col gap-2">
      <div className="overflow-hidden rounded-lg border bg-popover shadow-floating">
        <SessionSearchPanel query={query} onQueryChange={setQuery} results={searchSamples(query)} onOpen={(session, message) => setOpened(message ? `${session} at ${message}` : session)} />
      </div>
      <p className="text-2xs text-muted-foreground">Opened: {opened ?? 'nothing yet'}</p>
    </div>
  )
}

/** The real dialog, opened by the button or the shortcut. */
export function SessionSearchPaletteDemo() {
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  useShortcuts({ 'search-sessions': () => setOpen(true) })
  return (
    <>
      <Button variant="secondary" size="sm" onClick={() => setOpen(true)}>
        Search sessions
        <ShortcutHint id="search-sessions" />
      </Button>
      <SessionSearchPalette open={open} onOpenChange={setOpen} query={query} onQueryChange={setQuery} results={searchSamples(query)} onOpen={() => undefined} />
    </>
  )
}
