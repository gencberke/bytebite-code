import { MessageSquare, User } from 'lucide-react'
import { ProjectTile } from '@/components/session-list/project-tile'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command'
import { HighlightedText } from './highlighted-text'
import type { MessageResultView, SessionResultView, SessionSearchResultsView } from './session-search-view'

type SessionSearchPanelProps = {
  query: string
  onQueryChange: (query: string) => void
  results: SessionSearchResultsView
  /** Opens the session; with a message, scrolls to it. */
  onOpen: (sessionId: string, messageId?: string) => void
}

const groupClass = '[&_[cmdk-group-heading]]:px-2 [&_[cmdk-group-heading]]:pb-1 [&_[cmdk-group-heading]]:text-2xs [&_[cmdk-group-heading]]:font-medium [&_[cmdk-group-heading]]:text-muted-foreground'

/**
 * The body of the session search palette (orca-screens.md, answer 16). The engine searches;
 * the panel only shows what it is given, so cmdk's own filtering is off.
 */
export function SessionSearchPanel({ query, onQueryChange, results, onOpen }: SessionSearchPanelProps) {
  return (
    <Command shouldFilter={false} loop className="bg-transparent">
      <CommandInput value={query} onValueChange={onQueryChange} placeholder="Search sessions and messages" className="h-12" wrapperClassName="h-12 px-4" />
      <CommandList className="max-h-96 px-2 py-2">
        {results.kind === 'searching' ? (
          <p className="px-2 py-6 text-center text-xs text-muted-foreground">Searching…</p>
        ) : null}
        {results.kind === 'recent' ? (
          results.sessions.length === 0 ? (
            <p className="px-2 py-6 text-center text-xs text-muted-foreground">No sessions yet.</p>
          ) : (
            <CommandGroup heading="Recent" className={groupClass}>
              {results.sessions.map((session) => (
                <SessionResultRow key={session.sessionId} session={session} onOpen={onOpen} />
              ))}
            </CommandGroup>
          )
        ) : null}
        {results.kind === 'results' ? (
          <>
            <CommandEmpty className="py-6 text-center text-xs text-muted-foreground">No session or message matches “{query}”.</CommandEmpty>
            {results.sessions.length > 0 ? (
              <CommandGroup heading="Sessions" className={groupClass}>
                {results.sessions.map((session) => (
                  <SessionResultRow key={session.sessionId} session={session} onOpen={onOpen} />
                ))}
              </CommandGroup>
            ) : null}
            {results.messages.length > 0 ? (
              <CommandGroup heading="Messages" className={groupClass}>
                {results.messages.map((message) => (
                  <MessageResultRow key={message.messageId} message={message} onOpen={onOpen} />
                ))}
              </CommandGroup>
            ) : null}
          </>
        ) : null}
      </CommandList>
      <div className="flex items-center justify-end gap-3 border-t px-4 py-2 text-2xs text-muted-foreground">
        <span>↑↓ to move</span>
        <span>↵ to open</span>
        <span>Esc to close</span>
      </div>
    </Command>
  )
}

function SessionResultRow({ session, onOpen }: { session: SessionResultView; onOpen: SessionSearchPanelProps['onOpen'] }) {
  return (
    <CommandItem value={`session:${session.sessionId}`} onSelect={() => onOpen(session.sessionId)} className="h-9 gap-2.5 text-row">
      <ProjectTile project={session.project} />
      <span className="min-w-0 flex-1 truncate text-foreground">
        <HighlightedText text={session.title} matches={session.titleMatches} />
      </span>
      <SessionStateIcon state={session.state} />
      <span className="shrink-0 text-2xs text-muted-foreground">{session.project.name}</span>
      <span className="w-8 shrink-0 text-right text-2xs tabular-nums text-muted-foreground">{session.timeLabel}</span>
    </CommandItem>
  )
}

function MessageResultRow({ message, onOpen }: { message: MessageResultView; onOpen: SessionSearchPanelProps['onOpen'] }) {
  const Icon = message.author === 'user' ? User : MessageSquare
  return (
    <CommandItem value={`message:${message.messageId}`} onSelect={() => onOpen(message.sessionId, message.messageId)} className="items-start gap-2.5 py-2">
      <span className="flex size-5 shrink-0 items-center justify-center">
        <Icon className="size-3.5" aria-label={message.author === 'user' ? 'Your message' : 'Agent reply'} />
      </span>
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="line-clamp-2 text-xs text-muted-foreground">
          <HighlightedText text={message.snippet} matches={message.snippetMatches} />
        </span>
        <span className="flex min-w-0 items-center gap-1.5 text-2xs text-muted-foreground">
          <ProjectTile project={message.project} className="size-3.5 text-3xs" />
          <span className="truncate">{message.sessionTitle}</span>
          <span aria-hidden="true">·</span>
          <span className="shrink-0 tabular-nums">{message.timeLabel}</span>
        </span>
      </span>
    </CommandItem>
  )
}
