import { PlainNotice, TonedNotice } from '@/components/session-timeline/notice-row'
import { Button } from '@/components/ui/button'

export function LaunchConnectionNotice({
  provider,
  checking,
  error,
  onRefresh
}: {
  provider: string
  checking: boolean
  error?: string
  onRefresh: () => void
}) {
  if (!checking && !error) return null
  return (
    <div data-slot="provider-setup" className="flex flex-col gap-2">
      {checking ? <PlainNotice>Checking {provider}…</PlainNotice> : null}
      {error ? (
        <TonedNotice
          notice={{ tone: 'error', title: `${provider} is unavailable`, body: error }}
          actions={
            <Button variant="outline" size="sm" onClick={onRefresh} disabled={checking}>
              Check {provider}
            </Button>
          }
        />
      ) : null}
    </div>
  )
}
