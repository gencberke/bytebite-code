import { Button } from '@/components/ui/button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { PlainNotice, TonedNotice } from './notice-row'

/**
 * The history store failed; nothing can be sent until restart. After a refused write saved history
 * stays readable, so the notice says that saving stopped rather than that history is unavailable.
 */
export function StorageErrorNotice({
  error,
  path,
  savingStopped = false
}: {
  error: string
  path?: string
  savingStopped?: boolean
}) {
  const detail = path ? `${error} · ${path}` : error
  return (
    <div data-slot="storage-error">
      <TonedNotice
        notice={
          savingStopped
            ? {
                tone: 'error',
                title: 'Saving stopped',
                body: `Saved history can still be read. Restart ByteBite Code to save new work. ${detail}`
              }
            : { tone: 'error', title: 'History unavailable', body: detail }
        }
      />
    </div>
  )
}

/** Provider processes left by an earlier run could not be cleaned up. */
export function RuntimeRecoveryNotice({ error }: { error: string }) {
  return (
    <div data-slot="runtime-recovery-error">
      <TonedNotice notice={{ tone: 'error', title: 'Earlier provider work could not be cleaned up', body: error }} />
    </div>
  )
}

/** A command the engine refused or could not run, with its reason. */
export function ActionErrorNotice({ error, onDismiss }: { error: string; onDismiss?: () => void }) {
  return (
    <TonedNotice
      notice={{ tone: 'error', title: 'Could not complete the action', body: error }}
      actions={
        onDismiss ? (
          <Button variant="ghost" size="sm" onClick={onDismiss}>
            Dismiss
          </Button>
        ) : undefined
      }
    />
  )
}

/**
 * The selected provider's version (D-54, GEN-136). An old version warns and can be put away while
 * work continues; a broken one refuses work, and the draft stays in the composer. The message is
 * the engine's and names the version to install. Owner approved (GEN-137).
 */
export function ProviderVersionNotice({
  provider,
  compatibility,
  message,
  updateVersion,
  onUpdate,
  onDismiss,
  onOpenSettings
}: {
  provider: string
  compatibility: 'unsupported' | 'broken'
  message: string
  /** The version an update would install, when ByteBite Code can run it. */
  updateVersion?: string
  onUpdate?: () => void
  onDismiss?: () => void
  /** Settings → Providers, the way on when ByteBite Code cannot update this install. */
  onOpenSettings?: () => void
}) {
  const broken = compatibility === 'broken'
  const actions = (
    <>
      {updateVersion && onUpdate ? (
        <Button variant="outline" size="sm" onClick={onUpdate}>
          Update to {updateVersion}
        </Button>
      ) : onOpenSettings ? (
        <Button variant="outline" size="sm" onClick={onOpenSettings}>
          Provider settings
        </Button>
      ) : null}
      {!broken && onDismiss ? (
        <Button variant="ghost" size="sm" onClick={onDismiss}>
          Dismiss
        </Button>
      ) : null}
    </>
  )
  return (
    <div data-slot="provider-version-notice" data-compatibility={compatibility}>
      <TonedNotice
        notice={{
          tone: broken ? 'error' : 'warning',
          // A broken version refuses work: the title says so; the engine's message says what to install.
          title: broken ? `Sending to ${provider} is blocked` : `Unsupported ${provider} version`,
          body: message
        }}
        actions={(updateVersion && onUpdate) || onOpenSettings || (!broken && onDismiss) ? actions : undefined}
      />
    </div>
  )
}

const statusTitles = {
  'signed-out': (provider: string) => `${provider} is not signed in`,
  missing: (provider: string) => `${provider} is not installed`,
  failed: (provider: string) => `${provider} could not be checked`
}

/**
 * The open Session's provider cannot start work, so a message would fail as a Turn (GEN-245,
 * after T3 Code's provider status banner). The version notice's recipe and place, as a warning;
 * the message is the check's own and Settings is where the account is fixed.
 */
export function ProviderStatusNotice({
  provider,
  status,
  message,
  onOpenSettings,
  onDismiss
}: {
  provider: string
  status: keyof typeof statusTitles
  message: string
  onOpenSettings?: () => void
  onDismiss?: () => void
}) {
  return (
    <div data-slot="provider-status-notice" data-provider-status={status}>
      <TonedNotice
        notice={{ tone: 'warning', title: statusTitles[status](provider), body: message }}
        actions={
          onOpenSettings || onDismiss ? (
            <>
              {onOpenSettings ? (
                <Button variant="outline" size="sm" onClick={onOpenSettings}>
                  Open Settings
                </Button>
              ) : null}
              {onDismiss ? (
                <Button variant="ghost" size="sm" onClick={onDismiss}>
                  Dismiss
                </Button>
              ) : null}
            </>
          ) : undefined
        }
      />
    </div>
  )
}

/** While a provider updates, new messages to it wait; running turns go on (GEN-80). Owner approved (GEN-137). */
export function ProviderUpdatingNotice({ provider, version }: { provider: string; version: string }) {
  return (
    <div data-slot="provider-updating-notice">
      <PlainNotice icon={<PendingIcon />}>
        Updating {provider} to {version}. New messages to {provider} can be sent once its update finishes.
      </PlainNotice>
    </div>
  )
}

/** How a settled Turn ended, when it did not simply complete, and what was not saved. */
export function TurnOutcomeNotice({
  status,
  error,
  failureDetail,
  unsavedContent,
  onTryAgain
}: {
  status: 'completed' | 'interrupted' | 'failed'
  error?: string
  failureDetail?: string
  /** A message was still streaming when the Turn ended; its unfinished text is not kept. */
  unsavedContent: boolean
  /** Sends the failed Turn's message again as it was. */
  onTryAgain?: () => void
}) {
  return (
    <>
      {/* A stopped reply keeps the text it had shown, so this speaks only when text was really lost. */}
      {unsavedContent ? <PlainNotice>Unfinished message content was not saved.</PlainNotice> : null}
      {error ? (
        <TonedNotice
          notice={{
            tone: 'error',
            title: status === 'interrupted' ? 'Turn interrupted' : 'Turn failed',
            body: error,
            details: failureDetail
          }}
          actions={
            onTryAgain ? (
              <Button variant="outline" size="sm" onClick={onTryAgain}>
                Try again
              </Button>
            ) : undefined
          }
        />
      ) : null}
    </>
  )
}
