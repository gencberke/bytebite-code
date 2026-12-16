import { usePresentationTime } from '@/lib/presentation-clock'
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
  continueDisabled?: boolean
  onCancelAutoContinue?: () => void
}

/** A turn cut off by a restart: Continue, or a countdown with Continue now and Cancel. */
export function InterruptedTurnNotice({
  notice,
  autoContinueAt,
  onContinue,
  continueDisabled = false,
  onCancelAutoContinue
}: InterruptedTurnNoticeProps) {
  const seconds = useSecondsUntil(autoContinueAt)

  if (autoContinueAt === undefined || seconds === undefined) {
    return (
      <TonedNotice
        notice={notice}
        actions={
          <Button variant="outline" size="sm" onClick={onContinue} disabled={continueDisabled}>
            Continue
          </Button>
        }
      />
    )
  }

  const blockedReason = notice.body ?? 'Work is unavailable.'
  return (
    <TonedNotice
      notice={{
        ...notice,
        body: continueDisabled
          ? seconds === 0
            ? blockedReason
            : `${blockedReason} Automatic continuation is scheduled in ${seconds}s. You can cancel it.`
          : seconds === 0
            ? 'Continuing…'
            : `Continuing in ${seconds}s. The provider picks up where it stopped.`
      }}
      actions={
        <>
          <Button variant="outline" size="sm" onClick={onContinue} disabled={seconds === 0 || continueDisabled}>
            Continue now
          </Button>
          {onCancelAutoContinue ? (
            <Button variant="ghost" size="sm" onClick={onCancelAutoContinue}>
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
  // A deadline can arrive between ticks while a different screen already subscribes.
  const now = usePresentationTime('current', at !== undefined)
  return at === undefined ? undefined : Math.max(0, Math.ceil((at - now) / 1000))
}
