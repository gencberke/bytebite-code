// Pending (GEN-72): the notice of a Turn stopped at a usage limit, in three variants for the owner
// to compare. Variant A is wired in the app; B and C are design alternatives only.
import { useState, type ReactNode } from 'react'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { LimitLine, LimitNotice, LimitTray } from './limit-notice'
import { limitNoticeSamples } from './limit-notice-samples'
import type { LimitNoticeView } from './limit-notice-view'
import { PlainNotice } from './notice-row'
import { SessionTurn } from './session-turn'
import { bars, prompt, settledRun } from './timeline-samples'
import { ToolRun } from './tool-run'
import { UserMessage } from './user-message'

const noop = { onResume() {}, onArm() {}, onCancel() {} }

/** The limited Turn with its notice where a failure notice would be. */
function LimitedTurn({ notice }: { notice: ReactNode }) {
  return (
    <SessionTurn
      user={<UserMessage message={prompt} />}
      bar={bars.failed}
      work={<ToolRun run={settledRun} />}
      kept={notice}
    />
  )
}

/** Resume at reset and Cancel switch the notice, as the engine's arm would. */
function Interactive({ variant }: { variant: 'notice' | 'tray' | 'line' }) {
  const [view, setView] = useState<LimitNoticeView>(limitNoticeSamples.resetKnown)
  const actions = {
    onResume() {},
    onArm: () => setView(limitNoticeSamples.armed),
    onCancel: () => setView(limitNoticeSamples.resetKnown)
  }
  if (variant === 'notice') return <LimitedTurn notice={<LimitNotice view={view} {...actions} />} />
  if (variant === 'line') return <LimitedTurn notice={<LimitLine view={view} {...actions} />} />
  return (
    <>
      <LimitedTurn notice={<PlainNotice>Usage limit reached.</PlainNotice>} />
      <div className="flex flex-col gap-2">
        <LimitTray view={view} {...actions} />
        <ComposerDemo turn="idle" />
      </div>
    </>
  )
}

const states = ['resetKnown', 'armed', 'resetUnknown', 'resetPassed', 'obstacle', 'past'] as const

/** Variant A (wired): a warning notice in the limited Turn, after the interrupted-Turn notice. */
export const noticeVariantA = defineFixture({
  render: () => (
    <ChatFrame>
      <Interactive variant="notice" />
      {states.map((state) => (
        <LimitNotice key={state} view={limitNoticeSamples[state]} {...noop} />
      ))}
      <LimitNotice view={limitNoticeSamples.armedTomorrow} {...noop} />
    </ChatFrame>
  )
})

/** Variant B (pending alternative): a tray on top of the composer, as T3 Code places it. */
export const trayVariantB = defineFixture({
  render: () => (
    <ChatFrame>
      <Interactive variant="tray" />
      {states.map((state) => (
        <LimitTray key={state} view={limitNoticeSamples[state]} {...noop} />
      ))}
    </ChatFrame>
  )
})

/** Variant C (pending alternative): one faint line with inline actions. */
export const lineVariantC = defineFixture({
  render: () => (
    <ChatFrame>
      <Interactive variant="line" />
      {states.map((state) => (
        <LimitLine key={state} view={limitNoticeSamples[state]} {...noop} />
      ))}
    </ChatFrame>
  )
})
