import { ChatIcon, UserIcon } from '@/components/ui/icons'
import type { ReactNode } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { SessionStateIcon } from '@/components/session-list/session-state-icon'
import { activityLabels } from '@/components/session-list/session-list-wording'
import type { SessionDevice } from '@/components/session-list/session-list-view'
import { deviceIcon } from '@/components/remote/remote-view'
import { cn } from '@/lib/class-names'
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
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { HighlightedText } from './highlighted-text'
import { asksForActions, matchCommands, type CommandMatch, type PaletteCommand } from './palette-commands'
import type { MessageResultView, SessionResultView, SessionSearchResultsView } from './session-search-view'
import { searchUnavailable } from './session-search-wording'

type SessionSearchPanelProps = {
  query: string
  onQueryChange: (query: string) => void
  missing?: boolean
  results: SessionSearchResultsView
  /** What the app can do from here; none hides the group. */
  commands?: PaletteCommand[]
  onCommand?: (command: PaletteCommand) => void
  /** Opens the session on its own computer; with a message, scrolls to it. */
  onOpen: (sessionId: string, messageId?: string, environmentId?: string) => void
}

/**
 * The body of the session search palette (orca-screens.md, answer 16). The engine searches;
 * the panel only shows what it is given, so cmdk's own filtering is off. The search icon, the
 * group headings and every row's leading mark share one left edge.
 */
export function SessionSearchPanel({
  query,
  onQueryChange,
  results,
  commands = [],
  missing,
  onOpen,
  onCommand
}: SessionSearchPanelProps) {
  const actionsOnly = asksForActions(query)
  // Actions wait for the Sessions' results: a row that arrived first would take Enter from the
  // Session being typed.
  const matches = actionsOnly || results.kind !== 'searching' ? matchCommands(commands, query) : []
  const actions = matches.length ? (
    <CommandGroup heading="Actions">
      {matches.map((match) => (
        <ActionRow key={match.command.id} match={match} onCommand={onCommand} />
      ))}
    </CommandGroup>
  ) : null
  const unavailable =
    results.kind === 'recent' || results.kind === 'results' ? searchUnavailable(results.unavailable ?? []) : undefined
  return (
    <Command shouldFilter={false} loop className="bg-transparent">
      <CommandInput
        aria-label="Search sessions, messages and actions"
        size="lg"
        value={query}
        onValueChange={onQueryChange}
        placeholder="Search sessions, or type > for actions"
      />
      {missing && (
        <p className="px-4 pt-2 text-xs text-muted-foreground" role="alert">
          That result is no longer available. Choose another result.
        </p>
      )}
      {results.kind === 'error' && !actionsOnly && (
        <div role="alert" className="flex items-center justify-center gap-2 p-3 text-row text-muted-foreground">
          Could not search sessions.
          <Button
            variant="ghost"
            size="xs"
            onClick={(event) => {
              event.currentTarget.closest('[cmdk-root]')?.querySelector<HTMLInputElement>('input')?.focus()
              results.retry()
            }}
          >
            Retry
          </Button>
        </div>
      )}
      <CommandList className="max-h-96 p-2">
        {actionsOnly ? (
          <>
            <CommandEmpty>No action matches.</CommandEmpty>
            {actions}
          </>
        ) : results.kind === 'searching' ? (
          <CommandStatus>Searching…</CommandStatus>
        ) : results.kind === 'recent' ? (
          <>
            {results.sessions.length > 0 ? (
              <CommandGroup heading="Recent">
                {results.sessions.map((session) => (
                  <SessionResultRow
                    key={`${session.environmentId}:${session.sessionId}`}
                    session={session}
                    onOpen={onOpen}
                  />
                ))}
              </CommandGroup>
            ) : actions ? null : (
              <CommandStatus>No other sessions yet.</CommandStatus>
            )}
            {actions}
            {unavailable && (
              <CommandStatus role="status" className="py-2 text-xs">
                {unavailable}
              </CommandStatus>
            )}
          </>
        ) : results.kind === 'results' ? (
          <>
            <CommandEmpty>No session, message or action matches “{query}”.</CommandEmpty>
            {results.sessions.length > 0 ? (
              <CommandGroup heading="Sessions">
                {results.sessions.map((session) => (
                  <SessionResultRow
                    key={`${session.environmentId}:${session.sessionId}`}
                    session={session}
                    onOpen={onOpen}
                  />
                ))}
              </CommandGroup>
            ) : null}
            {actions}
            {results.partial && <CommandStatus role="status">Searching…</CommandStatus>}
            {results.messages.length > 0 ? (
              <CommandGroup heading="Messages">
                {results.messages.map((message) => (
                  <MessageResultRow
                    key={JSON.stringify([message.environmentId, message.sessionId, message.messageId])}
                    message={message}
                    onOpen={onOpen}
                  />
                ))}
              </CommandGroup>
            ) : null}
            {unavailable && (
              <CommandStatus role="status" className="py-2 text-xs">
                {unavailable}
              </CommandStatus>
            )}
          </>
        ) : (
          actions
        )}
      </CommandList>
      <div className="flex min-h-control-lg items-center justify-end gap-4 border-t px-4 text-xs text-muted-foreground">
        <KeyHint keys={['↑', '↓']}>to move</KeyHint>
        <KeyHint keys={['↵']}>to select</KeyHint>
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

function ResultComputer({ device }: { device: SessionDevice }) {
  const Icon = deviceIcon(device.kind)
  return (
    <span
      data-slot="search-computer"
      title={device.name}
      className={cn(
        'flex min-w-0 max-w-36 shrink-0 items-center gap-1 text-xs text-muted-foreground',
        !device.online && 'opacity-50'
      )}
    >
      <Icon aria-hidden="true" className="size-3.5 shrink-0" />
      <bdi className="truncate">{device.name}</bdi>
      {!device.online && <span className="shrink-0">· {activityLabels.offline}</span>}
    </span>
  )
}

function SessionResultRow({
  session,
  onOpen
}: {
  session: SessionResultView
  onOpen: SessionSearchPanelProps['onOpen']
}) {
  return (
    <CommandItem
      value={`session:${session.environmentId}:${session.sessionId}`}
      onSelect={() => onOpen(session.sessionId, undefined, session.environmentId)}
      className="min-h-control-lg gap-2"
    >
      <ProviderMark provider={session.provider} className="size-5 items-center justify-center text-muted-foreground" />
      <span className="min-w-0 flex-1 truncate text-foreground">
        <HighlightedText text={session.title} matches={session.titleMatches} />
      </span>
      {session.device && <ResultComputer device={session.device} />}
      <SessionStateIcon state={session.state} />
      <span className="max-w-1/3 truncate text-xs text-muted-foreground">{session.project.name}</span>
      <span className="w-8 shrink-0 text-right text-xs tabular-nums text-muted-foreground">{session.timeLabel}</span>
    </CommandItem>
  )
}

function ActionRow({ match, onCommand }: { match: CommandMatch; onCommand?: (command: PaletteCommand) => void }) {
  const { command, labelMatches } = match
  const Icon = command.icon
  return (
    <CommandItem
      value={`action:${command.id}`}
      onSelect={() => onCommand?.(command)}
      className="min-h-control-lg gap-2"
    >
      <span className="flex size-5 shrink-0 items-center justify-center text-muted-foreground">
        <Icon className="size-4" />
      </span>
      <span className="shrink-0 text-foreground">
        <HighlightedText text={command.label} matches={labelMatches} />
      </span>
      <span className="min-w-0 flex-1 truncate text-xs text-muted-foreground">{command.detail}</span>
      {command.shortcut ? <ShortcutHint id={command.shortcut} className="text-xs text-muted-foreground" /> : null}
    </CommandItem>
  )
}

function MessageResultRow({
  message,
  onOpen
}: {
  message: MessageResultView
  onOpen: SessionSearchPanelProps['onOpen']
}) {
  const Icon = message.author === 'user' ? UserIcon : ChatIcon
  return (
    <CommandItem
      value={JSON.stringify(['message', message.environmentId, message.sessionId, message.messageId])}
      onSelect={() => onOpen(message.sessionId, message.messageId, message.environmentId)}
      className="items-start gap-2 py-2"
    >
      <span className="flex size-5 shrink-0 items-center justify-center">
        <Icon className="size-3.5" aria-label={message.author === 'user' ? 'Your message' : 'Agent reply'} />
      </span>
      <span className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="line-clamp-2 text-xs text-muted-foreground">
          <HighlightedText text={message.snippet} matches={message.snippetMatches} />
        </span>
        <span className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
          <span className="truncate text-foreground">{message.sessionTitle}</span>
          <span aria-hidden="true">·</span>
          <span className="max-w-1/3 shrink-0 truncate">{message.project.name}</span>
          {message.device && (
            <>
              <span aria-hidden="true">·</span>
              <ResultComputer device={message.device} />
            </>
          )}
          <span aria-hidden="true">·</span>
          <span className="shrink-0 tabular-nums">{message.timeLabel}</span>
        </span>
      </span>
    </CommandItem>
  )
}
