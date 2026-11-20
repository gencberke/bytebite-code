import { CircleAlert, CircleArrowUp, CircleCheck, TriangleAlert } from 'lucide-react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { CopyButton } from '@/components/session-timeline/copy-button'
import { Button } from '@/components/ui/button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { Spinner } from '@/components/ui/spinner'
import { StatusBarIcon } from './status-bar'
import type { ProviderUpdateEntryView, ProviderUpdateState, ProviderUpdatesView } from './status-bar-view'

type ProviderUpdateIndicatorProps = {
  updates: ProviderUpdatesView
  /** Runs every update Sphyrna can run itself; the button names them, so it asks nothing more. */
  onUpdate: () => void
  /** Tries the failed updates again. */
  onRetry?: () => void
  /** Puts away a failed or still-outdated notice; what remains shows again. */
  onDismiss: () => void
  /** Opens Settings → Providers, where each install's state and command are. */
  onOpenSettings?: () => void
  /** Fixtures only: render open and stay open when focus moves. */
  defaultOpen?: boolean
}

/**
 * Provider updates in the status bar, the icon after Settings (D-54, GEN-80). It is there only
 * while a provider has something to say: a newer version, an update running or just finished,
 * a failure, or a version that is still old after updating. The tooltip names the providers and
 * versions; the popover lists them and holds the one action. Owner approved (GEN-137).
 */
export function ProviderUpdateIndicator({
  updates,
  onUpdate,
  onRetry,
  onDismiss,
  onOpenSettings,
  defaultOpen
}: ProviderUpdateIndicatorProps) {
  const state = indicatorState(updates.entries)
  if (!state) return null
  const summary = summarize(
    state,
    updates.entries.filter((entry) => entry.state === state)
  )
  const runnable = updates.entries.filter((entry) => entry.state === 'available' && !entry.manualCommand)
  const updating = updates.entries.filter((entry) => entry.state === 'updating')
  return (
    <Popover defaultOpen={defaultOpen}>
      <PopoverTrigger asChild>
        <StatusBarIcon
          label={`Provider updates, ${summary}`}
          tooltip="Provider updates"
          hint={summary}
          className="text-sidebar-foreground"
        >
          <StateIcon state={state} />
        </StatusBarIcon>
      </PopoverTrigger>
      <PopoverContent
        side="top"
        align="start"
        className="flex w-80 flex-col gap-3 p-0 pb-3 text-xs"
        aria-label="Provider updates"
        tabIndex={-1}
        onFocusOutside={defaultOpen ? stayOpen : undefined}
        onOpenAutoFocus={focusPopover}
      >
        <div className="px-3 pt-3 font-medium text-muted-foreground">Provider updates</div>
        <ul className="flex flex-col gap-4 px-3">
          {updates.entries.map((entry) => (
            <UpdateEntry key={entry.instanceId ?? entry.provider.name} entry={entry} />
          ))}
        </ul>
        <Footer
          state={state}
          runnable={runnable}
          updating={updating}
          onUpdate={onUpdate}
          onRetry={onRetry}
          onDismiss={onDismiss}
          onOpenSettings={onOpenSettings}
          hasCommand={updates.entries.some(
            (entry) => entry.state === 'outdated' && !!(entry.manualCommand ?? entry.fallbackCommand)
          )}
        />
      </PopoverContent>
    </Popover>
  )
}

/** Which state the icon shows when providers differ: a running update first, then what needs the user. */
const precedence: ProviderUpdateState[] = ['updating', 'failed', 'outdated', 'updated', 'available']

function indicatorState(entries: ProviderUpdateEntryView[]) {
  return precedence.find((state) => entries.some((entry) => entry.state === state))
}

/** The glyph carries the state's color itself, so the bar's hover and open washes keep it. */
function StateIcon({ state }: { state: ProviderUpdateState }) {
  switch (state) {
    case 'available':
      return <CircleArrowUp />
    case 'updating':
      return <Spinner />
    case 'updated':
      return <CircleCheck className="text-status-success" />
    case 'failed':
      return <CircleAlert className="text-destructive" />
    case 'outdated':
      return <TriangleAlert className="text-status-warning-text" />
  }
}

/** The tooltip's line, in T3 Code's words. */
function summarize(state: ProviderUpdateState, entries: ProviderUpdateEntryView[]) {
  const [first] = entries
  if (!first) return ''
  const one = entries.length === 1
  const name = first.provider.name
  switch (state) {
    case 'available':
      return `${one ? 'Update' : 'Updates'} available: ${entries.map((entry) => `${entry.provider.name} ${entry.latestVersion}`).join(', ')}`
    case 'updating':
      return one ? `Updating ${name}` : `Updating ${entries.length} providers`
    case 'updated':
      return one ? `${name} updated: ${first.latestVersion}` : `${entries.length} providers updated`
    case 'failed':
      return one ? `${name} ${first.latestVersion} update failed` : `${entries.length} provider updates failed`
    case 'outdated':
      return one ? `${name} still needs an update` : `${entries.length} providers still need updates`
  }
}

/** One provider: its mark and name, where its update stands, and what the user can read or copy. */
function UpdateEntry({ entry }: { entry: ProviderUpdateEntryView }) {
  const command = entry.manualCommand ?? entry.fallbackCommand
  return (
    <li className="flex flex-col gap-2">
      <div className="flex items-center gap-2">
        <ProviderMark provider={entry.provider} />
        <span className="min-w-0 truncate font-medium text-foreground">{entry.provider.name}</span>
        <span className="ml-auto flex shrink-0 items-center gap-1.5 text-muted-foreground tabular-nums">
          <EntryStatus entry={entry} />
        </span>
      </div>
      {entry.state === 'updating' && entry.output ? (
        // The installer's latest line is the progress: it changes as the update moves on.
        <p className="truncate font-mono text-muted-foreground" aria-live="polite">
          {entry.output}
        </p>
      ) : null}
      {entry.state === 'failed' ? (
        <>
          {entry.output ? <InstallerOutput output={entry.output} /> : null}
          <p className="text-muted-foreground">
            {entry.provider.name} stays on {entry.currentVersion}.
          </p>
        </>
      ) : null}
      {entry.state === 'outdated' ? (
        <p className="text-muted-foreground">
          {entry.provider.name} still reports {entry.currentVersion} after updating.
        </p>
      ) : null}
      {command && entry.state !== 'updating' && entry.state !== 'updated' ? (
        <ManualCommand command={command} provider={entry.provider.name} failed={entry.state === 'failed'} />
      ) : null}
    </li>
  )
}

function EntryStatus({ entry }: { entry: ProviderUpdateEntryView }) {
  switch (entry.state) {
    case 'available':
      return (
        <>
          {entry.currentVersion} → <span className="text-foreground">{entry.latestVersion}</span>
        </>
      )
    case 'updating':
      return (
        <>
          <Spinner className="size-3.5" />
          Updating to {entry.latestVersion}
        </>
      )
    case 'updated':
      return (
        <>
          <CircleCheck className="size-3.5 text-status-success" />
          Updated to {entry.latestVersion}
        </>
      )
    case 'failed':
      return (
        <>
          <CircleAlert className="size-3.5 text-destructive" />
          Update to {entry.latestVersion} failed
        </>
      )
    case 'outdated':
      return (
        <>
          <TriangleAlert className="size-3.5 text-status-warning-text" />
          Still {entry.currentVersion}
        </>
      )
  }
}

/** The installer's last two lines, where the error is; Settings keeps the whole output. */
function InstallerOutput({ output }: { output: string }) {
  return (
    <pre className="surface-inset px-3 py-2 font-mono whitespace-pre-wrap wrap-break-word text-muted-foreground">
      {output.split('\n').slice(-2).join('\n')}
    </pre>
  )
}

/** A command the user runs in a terminal, for an install Sphyrna cannot update itself. */
function ManualCommand({ command, provider, failed }: { command: string; provider: string; failed: boolean }) {
  return (
    <div className="flex flex-col gap-1">
      <span className="text-muted-foreground">
        {failed ? 'Update it with its installer:' : 'Sphyrna cannot update this install. Run:'}
      </span>
      <div className="surface-inset flex min-w-0 items-center gap-1 py-0.5 pr-0.5 pl-3">
        <code className="min-w-0 flex-1 py-1 font-mono wrap-anywhere text-foreground">{command}</code>
        <CopyButton text={command} label={`Copy the ${provider} update command`} />
      </div>
    </div>
  )
}

/**
 * The popover's actions and what they do to work. The update action stays whenever a provider
 * can be updated, whatever another provider's state; the state's own actions sit beside it.
 */
function Footer({
  state,
  runnable,
  updating,
  onUpdate,
  onRetry,
  onDismiss,
  onOpenSettings,
  hasCommand
}: {
  state: ProviderUpdateState
  runnable: ProviderUpdateEntryView[]
  updating: ProviderUpdateEntryView[]
  onUpdate: () => void
  onRetry?: () => void
  onDismiss: () => void
  onOpenSettings?: () => void
  /** Whether a still-outdated provider shows a command to run. */
  hasCommand: boolean
}) {
  if (state === 'updating' && !runnable.length)
    return (
      <p className="px-3 text-muted-foreground">
        Running turns finish on the current version. {sendingWaits(updating)}
      </p>
    )
  const update = runnable.length ? (
    <div className="flex flex-col gap-2">
      <Button size="sm" className="w-full" onClick={onUpdate}>
        Update {names(runnable)}
      </Button>
      {state !== 'updating' ? (
        <p className="text-muted-foreground">Running turns finish on the current version. {sendingWaits(runnable)}</p>
      ) : null}
    </div>
  ) : null
  const settled = state === 'failed' || state === 'outdated'
  return (
    <div className="flex flex-col gap-3 px-3">
      {state === 'updating' ? (
        <p className="text-muted-foreground">Running turns finish on the current version. {sendingWaits(updating)}</p>
      ) : null}
      {state === 'updated' ? <p className="text-muted-foreground">New messages use the updated version.</p> : null}
      {settled ? (
        <div className="flex flex-wrap gap-2">
          {state === 'failed' && onRetry ? (
            <Button size="sm" variant={runnable.length ? 'outline' : 'default'} onClick={onRetry}>
              Try again
            </Button>
          ) : null}
          {/* Settings is the way on only when nothing else is offered. */}
          {onOpenSettings && state === 'outdated' && !hasCommand ? (
            <Button size="sm" variant="outline" onClick={onOpenSettings}>
              Provider settings
            </Button>
          ) : null}
          <Button size="sm" variant="ghost" onClick={onDismiss}>
            Dismiss
          </Button>
        </div>
      ) : null}
      {update}
    </div>
  )
}

/** One wording wherever sending meets an update (the composer says the same). */
const sendingWaits = (entries: ProviderUpdateEntryView[]) =>
  `New messages to ${names(entries)} can be sent once ${entries.length > 1 ? 'their updates finish' : 'its update finishes'}.`

const names = (entries: ProviderUpdateEntryView[]) => {
  const list = entries.map((entry) => entry.provider.name)
  return list.length > 1 ? `${list.slice(0, -1).join(', ')} and ${list.at(-1)}` : (list[0] ?? '')
}

const stayOpen = (event: Event) => event.preventDefault()

/**
 * Opening lands on the popover itself, so a held Enter cannot start an install and no copy
 * button's tooltip opens for focus the app moved; Tab reaches the controls.
 */
function focusPopover(event: Event) {
  event.preventDefault()
  ;(event.currentTarget as HTMLElement | null)?.focus()
}
