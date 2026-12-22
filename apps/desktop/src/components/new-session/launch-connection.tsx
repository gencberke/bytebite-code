import { PlainNotice, TonedNotice } from '@/components/session-timeline/notice-row'
import { Button } from '@/components/ui/button'

export function LaunchConnectionNotice({
  provider,
  none = false,
  checking,
  error,
  onRefresh,
  onOpenSettings
}: {
  provider: string
  /** Every provider was removed: there is nothing to check, only one to add (GEN-352). */
  none?: boolean
  checking: boolean
  error?: string
  onRefresh: () => void
  /** Settings → Providers, where an account signs in or its command is set (GEN-245). */
  onOpenSettings?: () => void
}) {
  if (none)
    return (
      <div data-slot="provider-setup">
        <TonedNotice
          notice={{
            tone: 'warning',
            title: 'No provider in your list',
            body: 'Add one in Settings → Providers to start a session.'
          }}
          actions={
            onOpenSettings ? (
              <Button variant="outline" size="sm" onClick={onOpenSettings}>
                Open Settings
              </Button>
            ) : undefined
          }
        />
      </div>
    )
  if (!checking && !error) return null
  return (
    <div data-slot="provider-setup" className="flex flex-col gap-2">
      {checking ? <PlainNotice>Checking {provider}…</PlainNotice> : null}
      {error ? (
        <TonedNotice
          notice={{ tone: 'error', title: `${provider} is unavailable`, body: error }}
          actions={
            <>
              <Button variant="outline" size="sm" onClick={onRefresh} disabled={checking}>
                Check {provider}
              </Button>
              {onOpenSettings ? (
                <Button variant="ghost" size="sm" onClick={onOpenSettings}>
                  Open Settings
                </Button>
              ) : null}
            </>
          }
        />
      ) : null}
    </div>
  )
}
