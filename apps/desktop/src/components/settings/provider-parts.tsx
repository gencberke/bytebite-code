import type { ReactNode } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import type { ProviderView } from '@/components/session-list/session-list-view'
import { CopyButton } from '@/components/session-timeline/copy-button'
import { ExclamationMarkCircleIcon, UpgradeIcon, WarningIcon } from '@/components/ui/icons'
import { PendingIcon } from '@/components/ui/pending-icon'
import { outdatedUpdateLabel } from '../status-bar/provider-update-wording'
import type { ProviderEntryUpdateView } from './provider-management-view'

/** A provider's mark on its tile, the lead of its row wherever providers are listed. */
export function ProviderTile({ mark }: { mark: ProviderView }) {
  return (
    <span
      aria-hidden="true"
      className="flex size-control-sm shrink-0 items-center justify-center rounded-md bg-muted text-foreground"
    >
      <ProviderMark provider={mark} />
    </span>
  )
}

/** A terminal command the user runs; the app only copies it. */
export function CommandToCopy({ command, label }: { command: string; label: string }) {
  return (
    <div className="surface-inset flex min-w-0 items-center gap-1 py-0.5 pr-0.5 pl-3 text-xs">
      <code className="min-w-0 flex-1 py-1 font-mono wrap-anywhere text-foreground select-text">{command}</code>
      <CopyButton text={command} label={label} />
    </div>
  )
}

/** The way back to a sign-in the CLI opened in the browser, when it printed its address. */
export function SignInPageLink({ url }: { url: string | null }) {
  if (!url) return null
  return (
    <a className="w-fit rounded-xs text-foreground underline focus-ring" href={url} target="_blank" rel="noreferrer">
      Open sign-in page
    </a>
  )
}

/** Why an action did not happen, beside what it was about. */
export function RowError({ children }: { children: ReactNode }) {
  return (
    <p role="alert" className="flex items-start gap-1.5 text-xs text-foreground">
      <ExclamationMarkCircleIcon className="mt-px size-3.5 shrink-0 text-destructive" />
      {children}
    </p>
  )
}

/**
 * Where this instance's update stands, under its details (GEN-137): a newer version, the
 * installer's latest line while it runs, its last output after a failure, a version still old
 * after updating (GEN-146), or the command to run for an install ByteBite Code cannot update.
 */
export function UpdateStatus({ update, provider }: { update: ProviderEntryUpdateView; provider: string }) {
  const command = update.manualCommand ?? update.fallbackCommand
  return (
    <div className="flex flex-col gap-2 text-xs">
      <p className="flex items-center gap-1.5 text-foreground">
        {update.state === 'updating' ? (
          <PendingIcon className="size-3.5" />
        ) : update.state === 'failed' ? (
          <ExclamationMarkCircleIcon className="size-3.5 text-destructive" />
        ) : update.state === 'outdated' ? (
          <WarningIcon className="size-3.5 text-status-warning-text" />
        ) : (
          <UpgradeIcon className="size-3.5" />
        )}
        {update.state === 'updating'
          ? `Updating to ${update.latestVersion}`
          : update.state === 'failed'
            ? `Update to ${update.latestVersion} failed`
            : update.state === 'outdated'
              ? outdatedUpdateLabel(provider, !!update.versionUnverified)
              : `Update available: ${update.latestVersion}`}
      </p>
      {update.state === 'updating' && update.output ? (
        <p className="truncate font-mono text-muted-foreground" aria-live="polite">
          {update.output}
        </p>
      ) : null}
      {/* A failure's output, or a note added to a finished install (a failed cleanup, an
          unverified version), which never replaces its result. */}
      {(update.state === 'failed' || update.state === 'outdated') && update.output ? (
        <pre
          tabIndex={0}
          aria-label="Installer output"
          className="surface-inset focus-ring max-h-32 overflow-auto px-3 py-2 font-mono whitespace-pre-wrap wrap-break-word text-muted-foreground"
        >
          {update.output}
        </pre>
      ) : null}
      {command && update.state !== 'updating' ? (
        <UpdateCommand
          provider={provider}
          command={command}
          fallback={update.state === 'failed' || (update.state === 'outdated' && !update.manualCommand)}
        />
      ) : null}
    </div>
  )
}

export function UpdateCommand({ provider, command, fallback }: { provider: string; command: string; fallback?: boolean }) {
  return (
    <div className="flex flex-col gap-1 text-xs">
      <span className="text-muted-foreground">
        {fallback ? 'Update it with its installer:' : 'ByteBite Code cannot update this install. Run:'}
      </span>
      <CommandToCopy command={command} label={`Copy the ${provider} update command`} />
    </div>
  )
}
