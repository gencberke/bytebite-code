import { SpeedometerLatencySpeedIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { PlainNotice } from './notice-row'
import type { LimitNoticeActions, LimitNoticeView } from './limit-notice-view'
import { limitObstacleLine, limitResetLine, limitTitle } from './limit-notice-wording'

type Props = { view: LimitNoticeView } & LimitNoticeActions

/** The notice's actions: Resume and Resume at reset, or Resume now and Cancel while armed. */
function limitActions(view: LimitNoticeView, actions: LimitNoticeActions) {
  if (view.past) return []
  if (view.autoResume)
    return [
      { label: view.pausedQueue ? 'Resume turn now' : 'Resume now', primary: true, run: actions.onResume },
      { label: 'Cancel', primary: false, run: actions.onCancel }
    ]
  return [
    { label: view.pausedQueue ? 'Resume turn' : 'Resume', primary: true, run: actions.onResume },
    ...(view.canArm ? [{ label: 'Resume at reset', primary: true, run: actions.onArm }] : [])
  ]
}

function body(view: LimitNoticeView) {
  return [limitResetLine(view), limitObstacleLine(view)].filter(Boolean).join(' ')
}

/**
 * A Turn stopped at the usage limit, in the place of its failure notice: one faint line with the
 * reset in local time or that it is unknown, and Resume and Resume at reset, or the armed resume
 * with Resume now and Cancel, inline (owner choice, GEN-72).
 */
export function LimitNotice({ view, ...actions }: Props) {
  const buttons = limitActions(view, actions)
  return (
    <div data-slot="limit-notice">
      <PlainNotice icon={<SpeedometerLatencySpeedIcon className="text-chat-warning" />}>
        <span className="mr-1">
          {limitTitle}. {body(view)}
        </span>
        {buttons.map((button) => (
          <Button key={button.label} variant="ghost" size="2xs" onClick={button.run}>
            {button.label}
          </Button>
        ))}
      </PlainNotice>
    </div>
  )
}
