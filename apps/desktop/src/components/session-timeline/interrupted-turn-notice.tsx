import { useEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import { TonedNotice } from './notice-row'
import type { TonedNoticeView } from './timeline-view'

type InterruptedTurnNoticeProps = {
  notice: TonedNoticeView
  /**
   * When the turn continues by itself (O10, answer 19): the General setting is on and the
   * provider can continue. The engine continues at this time; the notice only counts down.
   */
  autoContinueAt?: number
  onContinue: () => void
  onCancelAutoContinue?: () => void
}

/** A turn cut off by a restart: Continue, or a countdown with Continue now and Cancel. */
export function InterruptedTurnNotice({ notice, autoContinueAt, onContinue, onCancelAutoContinue }: InterruptedTurnNoticeProps) {
  const seconds = useSecondsUntil(autoContinueAt)

  if (autoContinueAt === undefined || seconds === undefined) {
    return (
      <TonedNotice
        notice={notice}
        actions={
          <Button variant="secondary" size="xs" onClick={onContinue}>
            Continue
          </Button>
        }
      />
    )
  }

  return (
    <TonedNotice
      notice={{
        ...notice,
        body: seconds > 0 ? `Continuing in ${seconds}s. The provider picks up where it stopped.` : 'Continuing…'
      }}
      actions={
        <>
          <Button variant="secondary" size="xs" onClick={onContinue} disabled={seconds === 0}>
            Continue now
          </Button>
          {onCancelAutoContinue ? (
            <Button variant="ghost" size="xs" onClick={onCancelAutoContinue} disabled={seconds === 0}>
              Cancel
            </Button>
          ) : null}
        </>
      }
    />
  )
}

/** Whole seconds left until `at`, updated each second; 0 once it has passed. */
function useSecondsUntil(at: number | undefined): number | undefined {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    if (at === undefined) return
    const timer = window.setInterval(() => setNow(Date.now()), 1000)
    return () => window.clearInterval(timer)
  }, [at])
  return at === undefined ? undefined : Math.max(0, Math.ceil((at - now) / 1000))
}
