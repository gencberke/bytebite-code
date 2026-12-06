// The notice of a Turn stopped at a usage limit (GEN-72): one faint line with inline actions, the
// owner's choice of the three variants compared on 2026-12-06.
import { useState } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { LimitNotice } from './limit-notice'
import { limitNoticeSamples } from './limit-notice-samples'
import type { LimitNoticeView } from './limit-notice-view'
import { SessionTurn } from './session-turn'
import { bars, prompt, settledRun } from './timeline-samples'
import { ToolRun } from './tool-run'
import { UserMessage } from './user-message'

const noop = { onResume() {}, onArm() {}, onCancel() {} }

/** The limited Turn with its notice where a failure notice would be; Resume at reset and Cancel
 * switch it, as the engine's arm would. */
function Interactive() {
  const [view, setView] = useState<LimitNoticeView>(limitNoticeSamples.resetKnown)
  return (
    <SessionTurn
      user={<UserMessage message={prompt} />}
      bar={bars.failed}
      work={<ToolRun run={settledRun} />}
      kept={
        <LimitNotice
          view={view}
          onResume={() => {}}
          onArm={() => setView(limitNoticeSamples.armed)}
          onCancel={() => setView(limitNoticeSamples.resetKnown)}
        />
      }
    />
  )
}

const states = ['resetKnown', 'armed', 'armedTomorrow', 'resetUnknown', 'resetPassed', 'obstacle', 'past'] as const

export const notice = defineFixture({
  render: () => (
    <ChatFrame>
      <Interactive />
      {states.map((state) => (
        <LimitNotice key={state} view={limitNoticeSamples[state]} {...noop} />
      ))}
    </ChatFrame>
  )
})
