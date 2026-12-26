// Fixture support: the palette over the sample search.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { useShortcuts } from '@/lib/use-shortcuts'
import { appCommands } from './app-commands'
import { SessionSearchPalette } from './session-search-palette'
import { SessionSearchPanel } from './session-search-panel'
import { searchSamples } from './session-search-samples'

const nothing = () => undefined
const commands = appCommands({
  newSession: nothing,
  projects: [
    { id: 'ledger', name: 'ledger-api', newSession: nothing },
    { id: 'reader', name: 'reader-app', newSession: nothing }
  ],
  addProject: nothing,
  waiting: { title: 'Rotate the signing keys', open: nothing },
  session: {
    title: 'Fix the reader’s scroll position',
    menu: {
      view: { pinned: false, unread: false },
      actions: {
        ids: { onCopySessionId: nothing, onCopyThreadId: nothing },
        onRename: nothing,
        onTogglePin: nothing,
        onToggleUnread: nothing,
        onArchive: nothing,
        onDelete: nothing
      }
    },
    stop: nothing,
    find: nothing,
    toggleChanges: nothing,
    showFiles: nothing
  },
  settings: {
    pages: ['general', 'appearance', 'scene', 'session-view', 'sessions', 'archive', 'notifications', 'providers', 'usage'],
    open: nothing
  },
  theme: { current: 'system', choose: nothing },
  sidebar: { toggle: nothing, showProjects: nothing, showActivity: nothing },
  showShortcuts: nothing
})

/** The panel alone, framed like the palette, so several states fit on one page. */
export function SessionSearchPanelDemo({ initialQuery = '' }: { initialQuery?: string }) {
  const [query, setQuery] = useState(initialQuery)
  const [opened, setOpened] = useState<string>()
  return (
    <div className="flex flex-col gap-2">
      <div className="surface-floating overflow-hidden">
        <SessionSearchPanel query={query} onQueryChange={setQuery} results={searchSamples(query)} commands={commands} onCommand={(command) => setOpened(command.label)} onOpen={(session, message) => setOpened(message ? `${session} at ${message}` : session)} />
      </div>
      <p className="text-xs text-muted-foreground">Opened: {opened ?? 'nothing yet'}</p>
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
      <SessionSearchPalette open={open} onOpenChange={setOpen} query={query} onQueryChange={setQuery} results={searchSamples(query)} commands={commands} onCommand={() => setOpen(false)} onOpen={() => setOpen(false)} />
    </>
  )
}
