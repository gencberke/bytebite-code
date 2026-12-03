import { useEffect, useEffectEvent, useMemo, useRef, useState } from 'react'
import { CheckCircleIcon, ExclamationMarkCircleIcon, UpgradeIcon, WarningIcon } from '@/components/ui/icons'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { CopyButton } from '@/components/session-timeline/copy-button'
import { Button } from '@/components/ui/button'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { Spinner } from '@/components/ui/spinner'
import { StatusBarIcon, useStatusMenuPlacement } from './status-bar'
import { outdatedUpdateLabel } from './provider-update-wording'
import type { ProviderUpdateEntryView, ProviderUpdateState, ProviderUpdatesView } from './status-bar-view'

type ProviderUpdateIndicatorProps = {
  updates: ProviderUpdatesView
  /** Runs every update ByteBite Code can run itself; the button names them, so it asks nothing more. */
  onUpdate: () => void
  /** Tries the failed and still-outdated updates again whose installer ByteBite Code runs. */
  onRetry?: () => void
  /** Puts away a failed or still-outdated notice; what remains shows again. */
  onDismiss: () => void
  /** Puts away the Updated notice once it has been in view for a moment (T3 Code). */
  onUpdatedSeen?: () => void
  /** An update or retry waits for its receipt: its buttons are disabled so a second click sends nothing. */
  updatePending?: boolean
  /** A dismiss waits for its receipt. */
  dismissPending?: boolean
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
  onUpdatedSeen,
  updatePending = false,
  dismissPending = false,
  onOpenSettings,
  defaultOpen
}: ProviderUpdateIndicatorProps) {
  const [open, setOpen] = useState(!!defaultOpen)
  const menu = useStatusMenuPlacement('start')
  const content = useRef<HTMLDivElement>(null)
  const state = indicatorState(updates.entries)
  // Updated passes on its own once it has been in view, counting only while it shows: the
  // window visible and focused, and the popover closed so it does not leave under the reader.
  useVisibleTimeout(
    state === 'updated' && !open && onUpdatedSeen
      ? updates.entries
          .filter((entry) => entry.state === 'updated')
          .map((entry) => `${entry.instanceId ?? entry.provider.name}@${entry.latestVersion}`)
          .join(' ')
      : undefined,
    updatedVisibleMs,
    onUpdatedSeen
  )
  // A control that leaves or is disabled under focus would drop it on the page; it stays in the popover.
  useEffect(() => {
    if (!open) return
    const frame = requestAnimationFrame(() => {
      if (!document.activeElement || document.activeElement === document.body) content.current?.focus()
    })
    return () => cancelAnimationFrame(frame)
  })
  const trigger = useMemo(() => keepFocusInStatusBar(content), [])
  // A popover that left with its last notice stays closed when the next notice arrives.
  if (!state && open) setOpen(false)
  if (!state) return null
  const summary = summarize(
    state,
    updates.entries.filter((entry) => entry.state === state)
  )
  const runnable = updates.entries.filter((entry) => entry.state === 'available' && !entry.manualCommand)
  const updating = updates.entries.filter((entry) => entry.state === 'updating')
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild ref={trigger}>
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
        {...menu}
        className="flex w-80 flex-col gap-3 p-0 pb-3 text-xs"
        aria-label="Provider updates"
        ref={content}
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
          onRetry={
            onRetry &&
            (state === 'failed' || updates.entries.some((entry) => entry.state === 'outdated' && !entry.manualCommand))
              ? onRetry
              : undefined
          }
          onDismiss={onDismiss}
          onOpenSettings={onOpenSettings}
          updatePending={updatePending}
          dismissPending={dismissPending}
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
      return <UpgradeIcon />
    case 'updating':
      return <Spinner />
    case 'updated':
      return <CheckCircleIcon className="text-status-success" />
    case 'failed':
      return <ExclamationMarkCircleIcon className="text-destructive" />
    case 'outdated':
      return <WarningIcon className="text-status-warning-text" />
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
      if (one) return outdatedUpdateLabel(name, first.currentVersion === null)
      return entries.some((entry) => entry.currentVersion === null)
        ? `${entries.length} provider updates to check`
        : `${entries.length} providers still need updates`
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
          {entry.currentVersion && (
            <p className="text-muted-foreground">
              {entry.provider.name} stays on {entry.currentVersion}.
            </p>
          )}
        </>
      ) : null}
      {entry.state === 'outdated' && entry.currentVersion ? (
        <p className="text-muted-foreground">
          {entry.provider.name} still reports {entry.currentVersion} after updating.
        </p>
      ) : null}
      {/* A note added to a finished install (a failed cleanup, an unverified version) never
          replaces its result. */}
      {(entry.state === 'updated' || entry.state === 'outdated') && entry.output ? (
        <InstallerOutput output={entry.output} />
      ) : null}
      {command && entry.state !== 'updating' && entry.state !== 'updated' ? (
        <ManualCommand
          command={command}
          provider={entry.provider.name}
          fallback={entry.state === 'failed' || (entry.state === 'outdated' && !entry.manualCommand)}
        />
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
          <CheckCircleIcon className="size-3.5 text-status-success" />
          Updated to {entry.latestVersion}
        </>
      )
    case 'failed':
      return (
        <>
          <ExclamationMarkCircleIcon className="size-3.5 text-destructive" />
          Update to {entry.latestVersion} failed
        </>
      )
    case 'outdated':
      return (
        <>
          <WarningIcon className="size-3.5 text-status-warning-text" />
          {entry.currentVersion ? `Still ${entry.currentVersion}` : 'Version unverified'}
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

/**
 * A command the user runs in a terminal: for an install ByteBite Code cannot update itself, or as the
 * way out beside Try again after ByteBite Code's own update failed or left the old version.
 */
function ManualCommand({ command, provider, fallback }: { command: string; provider: string; fallback: boolean }) {
  return (
    <div className="flex flex-col gap-1">
      <span className="text-muted-foreground">
        {fallback ? 'Update it with its installer:' : 'ByteBite Code cannot update this install. Run:'}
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
  updatePending,
  dismissPending,
  hasCommand
}: {
  state: ProviderUpdateState
  runnable: ProviderUpdateEntryView[]
  updating: ProviderUpdateEntryView[]
  onUpdate: () => void
  /** Offered when a failed or still-outdated update can run again. */
  onRetry?: () => void
  onDismiss: () => void
  onOpenSettings?: () => void
  updatePending: boolean
  dismissPending: boolean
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
      <Button size="sm" className="w-full" disabled={updatePending} onClick={onUpdate}>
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
          {onRetry ? (
            <Button
              size="sm"
              variant={runnable.length ? 'outline' : 'default'}
              disabled={updatePending}
              onClick={onRetry}
            >
              Try again
            </Button>
          ) : null}
          {/* Settings is the way on only when nothing else is offered. */}
          {onOpenSettings && state === 'outdated' && !hasCommand && !onRetry ? (
            <Button size="sm" variant="outline" onClick={onOpenSettings}>
              Provider settings
            </Button>
          ) : null}
          <Button size="sm" variant="ghost" disabled={dismissPending} onClick={onDismiss}>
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

/** How long Updated shows before it passes, as T3 Code's `PROVIDER_UPDATE_SUCCESS_VISIBLE_MS`. */
export const updatedVisibleMs = 3000

/**
 * Calls `onDone` once the notice named by `key` has been in view for `ms`, counting only while
 * the window is visible and focused, as T3 Code's `ThreadToastVisibleAutoDismiss` does. Time
 * already counted for the same notice is kept while it is out of view; a new notice starts over.
 */
function useVisibleTimeout(key: string | undefined, ms: number, onDone: (() => void) | undefined) {
  const left = useRef<{ key: string; ms: number }>(undefined)
  const done = useEffectEvent(() => onDone?.())
  useEffect(() => {
    if (!key) return
    if (left.current?.key !== key) left.current = { key, ms }
    const remaining = left.current
    let started: number | undefined
    let timer: ReturnType<typeof setTimeout> | undefined
    const pause = () => {
      if (started === undefined) return
      remaining.ms = Math.max(0, remaining.ms - (Date.now() - started))
      started = undefined
      clearTimeout(timer)
    }
    const start = () => {
      if (started !== undefined || remaining.ms <= 0) return
      started = Date.now()
      timer = setTimeout(() => {
        remaining.ms = 0
        started = undefined
        done()
      }, remaining.ms)
    }
    const sync = () => (document.visibilityState === 'visible' && document.hasFocus() ? start() : pause())
    sync()
    document.addEventListener('visibilitychange', sync)
    window.addEventListener('focus', sync)
    window.addEventListener('blur', sync)
    return () => {
      document.removeEventListener('visibilitychange', sync)
      window.removeEventListener('focus', sync)
      window.removeEventListener('blur', sync)
      pause()
    }
  }, [key, ms])
}

/**
 * When the indicator leaves the bar while it or its popover holds focus (its last notice was
 * dismissed or passed), focus moves to the bar's first control, Settings, not the page; on the
 * floating sidebar's rail, to the rail's first control.
 */
function keepFocusInStatusBar(content: { current: HTMLElement | null }) {
  return (node: HTMLButtonElement | null) => {
    if (!node) return
    const bar = node.closest('[data-slot="status-bar"], [data-slot="sidebar-rail"]')
    return () => {
      const active = document.activeElement
      if (active && active !== document.body && active !== node && !content.current?.contains(active)) return
      requestAnimationFrame(() => {
        // StrictMode detaches and attaches the ref once on mount; the indicator has left only if its
        // button has.
        if (node.isConnected) return
        if (document.activeElement && document.activeElement !== document.body) return
        bar?.querySelector<HTMLElement>('button')?.focus()
      })
    }
  }
}

/**
 * Opening lands on the popover itself, so a held Enter cannot start an install and no copy
 * button's tooltip opens for focus the app moved; Tab reaches the controls.
 */
function focusPopover(event: Event) {
  event.preventDefault()
  ;(event.currentTarget as HTMLElement | null)?.focus()
}
