import { InterruptedTurnNotice } from './interrupted-turn-notice'
import { TonedNotice } from './notice-row'

export type RecoveryNoticeView = { reason: string; canContinue: boolean; autoContinueAt?: number }
/** Pending connection of the existing interrupted-Turn composite. */
export function RecoveryNotice({
  view,
  onContinue,
  onCancel
}: {
  view: RecoveryNoticeView
  onContinue(): void
  onCancel(): void
}) {
  const notice = { tone: 'warning' as const, title: 'Work was interrupted by an app restart', body: view.reason }
  return (
    <div data-slot="history-recovery">
      {view.canContinue || view.autoContinueAt !== undefined ? (
        <InterruptedTurnNotice
          notice={notice}
          autoContinueAt={view.autoContinueAt}
          onContinue={onContinue}
          continueDisabled={!view.canContinue}
          onCancelAutoContinue={onCancel}
        />
      ) : (
        <TonedNotice notice={notice} />
      )}
    </div>
  )
}
