import { SpeedometerLatencySpeedIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import { PlainNotice, TonedNotice } from './notice-row'
import type { LimitNoticeActions, LimitNoticeView } from './limit-notice-view'
import { limitObstacleLine, limitResetLine, limitTitle } from './limit-notice-wording'

type Props = { view: LimitNoticeView } & LimitNoticeActions

/** The actions every variant offers, in its own button style. */
function limitActions(view: LimitNoticeView, actions: LimitNoticeActions) {
  if (view.past) return []
  if (view.autoResume)
    return [
      { label: 'Resume now', primary: true, run: actions.onResume },
      { label: 'Cancel', primary: false, run: actions.onCancel }
    ]
  return [
    { label: 'Resume', primary: true, run: actions.onResume },
    ...(view.canArm ? [{ label: 'Resume at reset', primary: false, run: actions.onArm }] : [])
  ]
}

function body(view: LimitNoticeView) {
  return [limitResetLine(view), limitObstacleLine(view)].filter(Boolean).join(' ')
}

/**
 * A Turn stopped at the usage limit, in the place of its failure notice (variant A): the reset in
 * local time or that it is unknown, Resume, and Resume at reset or the armed resume with Cancel.
 */
export function LimitNotice({ view, ...actions }: Props) {
  const buttons = limitActions(view, actions)
  return (
    <div data-slot="limit-notice">
      <TonedNotice
        notice={{ tone: 'warning', title: limitTitle, body: body(view), details: view.details }}
        actions={
          buttons.length ? (
            <>
              {buttons.map((button) => (
                <Button
                  key={button.label}
                  variant={button.primary ? 'outline' : 'ghost'}
                  size="sm"
                  onClick={button.run}
                >
                  {button.label}
                </Button>
              ))}
            </>
          ) : undefined
        }
      />
    </div>
  )
}

/**
 * Variant B, pending: the limit as a tray on top of the composer, in view while the timeline
 * scrolls, as T3 Code places it. The timeline keeps one quiet line.
 */
export function LimitTray({ view, ...actions }: Props) {
  const buttons = limitActions(view, actions)
  return (
    <section
      data-slot="limit-tray"
      role="status"
      aria-label={limitTitle}
      className="mx-composer-tray -mb-2 flex min-h-control-sm items-center gap-2 rounded-t-lg rounded-b-none border-b-0 px-3 py-1 surface-glass text-xs text-chat-foreground"
    >
      <SpeedometerLatencySpeedIcon aria-hidden="true" className="size-3.5 shrink-0 text-chat-warning" />
      <span className="shrink-0 font-medium text-chat-foreground-strong">{limitTitle}</span>
      <span className="min-w-0 flex-1 truncate text-chat-foreground-faint">{body(view)}</span>
      {buttons.map((button) => (
        <Button key={button.label} variant={button.primary ? 'outline' : 'ghost'} size="2xs" onClick={button.run}>
          {button.label}
        </Button>
      ))}
    </section>
  )
}

/**
 * Variant C, pending: one faint line in the timeline with its actions inline, the quietest form.
 */
export function LimitLine({ view, ...actions }: Props) {
  const buttons = limitActions(view, actions)
  return (
    <div data-slot="limit-line">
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
