import { ChatIcon, UserIcon } from '@/components/ui/icons'
import type { ReactNode } from 'react'
import { ProjectIcon } from '@/components/session-list/project-icon'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandStatus
} from '@/components/ui/command'
import { Button } from '@/components/ui/button'
import { Kbd } from '@/components/ui/kbd'
import { HighlightedText } from './highlighted-text'
import type { MessageResultView, SessionResultView, SessionSearchResultsView } from './session-search-view'

type SessionSearchPanelProps = {
  query: string
  onQueryChange: (query: string) => void
  missing?: boolean
  results: SessionSearchResultsView
  /** Opens the session; with a message, scrolls to it. */
  onOpen: (sessionId: string, messageId?: string) => void
}

/**
 * The body of the session search palette (orca-screens.md, answer 16). The engine searches;
 * the panel only shows what it is given, so cmdk's own filtering is off. The search icon, the
 * group headings and every row's leading mark share one left edge.
 */
export function SessionSearchPanel({ query, onQueryChange, results, missing, onOpen }: SessionSearchPanelProps) {
  return (
    <Command shouldFilter={false} loop className="bg-transparent">
      <CommandInput aria-label="Search sessions and messages" size="lg" value={query} onValueChange={onQueryChange} placeholder="Search sessions and messages" />
      {missing && <p className="px-4 pt-2 text-xs text-muted-foreground" role="alert">That result is no longer available. Choose another result.</p>}
      {results.kind === 'error' && (
        <div role="alert" className="flex items-center justify-center gap-2 p-3 text-row text-muted-foreground">
          Could not search sessions.
          <Button variant="ghost" size="xs" onClick={(event) => {
            event.currentTarget.closest('[cmdk-root]')?.querySelector<HTMLInputElement>('input')?.focus()
            results.retry()
          }}>Retry</Button>
        </div>
      )}
      <CommandList className="max-h-96 p-2">
        {results.kind === 'searching' ? <CommandStatus>Searching…</CommandStatus> : null}
        {results.kind === 'recent' ? (
          results.sessions.length === 0 ? (
            <CommandStatus>No other sessions yet.</CommandStatus>
          ) : (
            <CommandGroup heading="Recent">
              {results.sessions.map((session) => (
                <SessionResultRow key={session.sessionId} session={session} onOpen={onOpen} />
              ))}
            </CommandGroup>
          )
        ) : null}
        {results.kind === 'results' ? (
          <>
            <CommandEmpty>No session or message matches “{query}”.</CommandEmpty>
            {results.sessions.length > 0 ? (
              <CommandGroup heading="Sessions">
                {results.sessions.map((session) => (
                  <SessionResultRow key={session.sessionId} session={session} onOpen={onOpen} />
                ))}
              </CommandGroup>
            ) : null}
            {results.messages.length > 0 ? (
              <CommandGroup heading="Messages">
                {results.messages.map((message) => (
                  <MessageResultRow key={JSON.stringify([message.sessionId, message.messageId])} message={message} onOpen={onOpen} />
                ))}
              </CommandGroup>
            ) : null}
          </>
        ) : null}
      </CommandList>
      <div className="flex min-h-control-lg items-center justify-end gap-4 border-t px-4 text-xs text-muted-foreground">
        <KeyHint keys={['↑', '↓']}>to move</KeyHint>
        <KeyHint keys={['↵']}>to open</KeyHint>
        <KeyHint keys={['Esc']}>to close</KeyHint>
      </div>
    </Command>
  )
}

function KeyHint({ keys, children }: { keys: string[]; children: ReactNode }) {
  return (
    <span className="flex items-center gap-1.5">
      <span className="flex items-center gap-0.5">
        {keys.map((key) => (
          <Kbd key={key}>{key}</Kbd>
        ))}
      </span>
      {children}
    </span>
  )
}

function SessionResultRow({ session, onOpen }: { session: SessionResultView; onOpen: SessionSearchPanelProps['onOpen'] }) {
  return (
    <CommandItem value={`session:${session.sessionId}`} onSelect={() => onOpen(session.sessionId)} className="min-h-control-lg gap-2">
      <ProjectIcon className="text-muted-foreground" />
      <span className="min-w-0 flex-1 truncate text-foreground">
        <HighlightedText text={session.title} matches={session.titleMatches} />
      </span>
      <SessionStateIcon state={session.state} />
      <span className="max-w-1/3 truncate text-xs text-muted-foreground">{session.project.name}</span>
      <span className="w-8 shrink-0 text-right text-xs tabular-nums text-muted-foreground">{session.timeLabel}</span>
    </CommandItem>
  )
}

function MessageResultRow({ message, onOpen }: { message: MessageResultView; onOpen: SessionSearchPanelProps['onOpen'] }) {
  const Icon = message.author === 'user' ? UserIcon : ChatIcon
  return (
    <CommandItem value={JSON.stringify([message.sessionId, message.messageId])} onSelect={() => onOpen(message.sessionId, message.messageId)} className="items-start gap-2 py-2">
      <span className="flex size-5 shrink-0 items-center justify-center">
        <Icon className="size-3.5" aria-label={message.author === 'user' ? 'Your message' : 'Agent reply'} />
      </span>
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="line-clamp-2 text-xs text-muted-foreground">
          <HighlightedText text={message.snippet} matches={message.snippetMatches} />
        </span>
        <span className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
          <ProjectIcon className="size-3.5" />
          <span className="truncate">{message.sessionTitle}</span>
          <span aria-hidden="true">·</span>
          <span className="shrink-0 tabular-nums">{message.timeLabel}</span>
        </span>
      </span>
    </CommandItem>
  )
}
