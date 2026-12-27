import type { SceneBehindText, SceneStrength } from '@/components/brand/scene-backdrop'
import type { SceneId } from '@/components/brand/scenes'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { bars, prompt } from '@/components/session-timeline/timeline-samples'
import { UserMessage } from '@/components/session-timeline/user-message'
import { defineFixture } from '@/fixtures/define-fixture'
import { SessionScene } from './session-scene'
import { SessionView } from './session-view'
import { turns } from './turn-navigator-samples'

/** A conversation with the scene behind it, as Appearance → Show in sessions gives. */
function Behind({
  scene,
  strength,
  behindText
}: {
  scene: SceneId
  strength?: SceneStrength
  behindText?: SceneBehindText
}) {
  return (
    <div className="relative flex h-170 w-full flex-col bg-chat-canvas">
      <SessionScene view={{ scene, strength, behindText }} moving={false}>
        <SessionView
          timeline={turns.map((turn, index) => (
            <SessionTurn
              key={turn.prompt}
              user={<UserMessage message={{ ...prompt, text: turn.prompt, timeLabel: `2:0${index} PM` }} />}
              bar={{ ...bars.completed, durationLabel: turn.duration }}
              work={null}
              answer={
                <AssistantMessage
                  message={{ text: turn.detail ?? turn.reply, timeLabel: `2:0${index} PM` }}
                  showControls
                />
              }
            />
          ))}
          composer={<ComposerDemo codex />}
        />
      </SessionScene>
    </div>
  )
}

export const ocean = defineFixture({ width: 1120, render: () => <Behind scene="ocean" /> })
export const orbit = defineFixture({ width: 1120, render: () => <Behind scene="orbit" /> })
export const bold = defineFixture({ width: 1120, render: () => <Behind scene="orbit" strength="bold" /> })
/** The scene kept behind the text, by the two amounts Settings → Scene offers. */
export const fadedBehindText = defineFixture({
  width: 1120,
  render: () => <Behind scene="orbit" behindText="faded" />
})
export const visibleBehindText = defineFixture({
  width: 1120,
  render: () => <Behind scene="orbit" behindText="visible" />
})
export const wormRoad = defineFixture({ width: 1400, render: () => <Behind scene="wormRoad" /> })
