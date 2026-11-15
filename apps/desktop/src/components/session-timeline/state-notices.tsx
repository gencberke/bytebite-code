import { Button } from '@/components/ui/button'
import { PlainNotice, TonedNotice } from './notice-row'

/** The history store cannot be read or written; nothing can be sent until it can. */
export function StorageErrorNotice({ error, path }: { error: string; path?: string }) {
  return (
    <div data-slot="storage-error">
      <TonedNotice
        notice={{ tone: 'error', title: 'History unavailable', body: path ? `${error} · ${path}` : error }}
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
export function ActionErrorNotice({ error }: { error: string }) {
  return <TonedNotice notice={{ tone: 'error', title: 'Could not complete the action', body: error }} />
}

/**
 * A provider version outside the tested list (D-28). Work waits for the acknowledgement; the
 * warning stays for the rest of the app run.
 */
export function UntestedVersionNotice({
  provider,
  version,
  acknowledged,
  onAcknowledge
}: {
  provider: string
  version: string
  acknowledged: boolean
  onAcknowledge: () => void
}) {
  return (
    <div data-slot="version-warning">
      <TonedNotice
        notice={{
          tone: 'warning',
          title: `${provider} ${version} has not been tested with Sphyrna`,
          body: acknowledged
            ? 'Compatibility is unverified. You chose to use it for this app run.'
            : 'Compatibility is unverified. Sessions can start once you choose to use it.'
        }}
        actions={
          acknowledged ? undefined : (
            <Button variant="secondary" size="sm" onClick={onAcknowledge}>
              Use this version for this app run
            </Button>
          )
        }
      />
    </div>
  )
}

/** How a settled Turn ended, when it did not simply complete, and what was not saved. */
export function TurnOutcomeNotice({
  status,
  error,
  unsavedContent
}: {
  status: 'completed' | 'interrupted' | 'failed'
  error?: string
  /** A message was still streaming when the Turn ended; its unfinished text is not kept. */
  unsavedContent: boolean
}) {
  return (
    <>
      {/* An interruption's own line already says that unfinished content is not saved. */}
      {unsavedContent && (status !== 'interrupted' || error) ? (
        <PlainNotice>Unfinished message content was not saved.</PlainNotice>
      ) : null}
      {error ? (
        <TonedNotice
          notice={{ tone: 'error', title: status === 'interrupted' ? 'Turn interrupted' : 'Turn failed', body: error }}
        />
      ) : status === 'interrupted' ? (
        <PlainNotice>Interrupted. Completed messages are saved; unfinished content is not saved.</PlainNotice>
      ) : null}
    </>
  )
}
