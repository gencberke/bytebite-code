import { InterruptedTurnNotice } from './interrupted-turn-notice'
import { TonedNotice } from './notice-row'

export type RecoveryNoticeView = { reason: string; canContinue: boolean; autoContinueAt?: number }
/**
 * The interrupted-Turn notice after an unexpected restart, in the approved notice's words
 * (`plans-and-notices`); the engine's reason is the body.
 */
export function RecoveryNotice({
  view,
  onContinue,
  onCancel
}: {
  view: RecoveryNoticeView
  onContinue(): void
  onCancel(): void
}) {
  const notice = {
    tone: 'warning' as const,
    title: 'This turn was interrupted when ByteBite Code closed.',
    body: view.reason
  }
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
