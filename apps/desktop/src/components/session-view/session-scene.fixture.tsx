import type { SceneBehindText, SceneStrength } from '@/components/brand/scene-backdrop'
import type { SceneId } from '@/components/brand/scenes'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { bars, prompt } from '@/components/session-timeline/timeline-samples'
import { UserMessage } from '@/components/session-timeline/user-message'
import { defineFixture } from '@/fixtures/define-fixture'
import { AppShell } from '@/components/app-shell/app-shell'
import { NavigationButtons } from '@/components/app-shell/navigation-buttons'
import { SidebarContent } from '@/components/app-shell/sidebar-content'
import { SessionMachine } from '@/components/remote/session-machine'
import type { SessionComputer } from '@/components/remote/session-computer'
import { SessionInspector } from '@/components/session-inspector/session-inspector'
import { inspector } from '@/components/session-inspector/session-inspector-samples'
import { ActivityByAttentionSample } from '@/components/session-list/sidebar-samples'
import { SessionTabsDemo } from '@/components/session-tabs/session-tabs-demo'
import { StatusBarDemo } from '@/components/status-bar/status-bar-demo'
import { useState } from 'react'
import { SessionActions } from './session-actions'
import { SessionScene } from './session-scene'
import { SessionView } from './session-view'
import { turns } from './turn-navigator-samples'

/** A conversation with the scene behind it, as Appearance → Show in sessions gives. */
function Behind({
  scene,
  strength,
  behindText,
  inspectorOpen,
  className = 'h-170'
}: {
  inspectorOpen?: boolean
  className?: string
  scene: SceneId
  strength?: SceneStrength
  behindText?: SceneBehindText
}) {
  return (
    <div className={`relative flex min-h-0 w-full flex-col bg-chat-canvas ${className}`}>
      <SessionScene view={{ scene, strength, behindText }} moving={false} inspectorOpen={inspectorOpen}>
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

const server: SessionComputer = { name: 'mac-server', kind: 'desktop', remote: true, connection: 'connected' }

/** The assembled window: cards that float over one scene, and the machine a remote Session runs on. */
function Window({
  details: initial = false,
  collapsed: hidden = false,
  peek,
  computer = server
}: {
  details?: boolean
  collapsed?: boolean
  peek?: boolean
  computer?: SessionComputer
}) {
  const [details, setDetails] = useState(initial)
  const [collapsed, setCollapsed] = useState(hidden)
  return (
    <div className="relative flex h-210 overflow-hidden rounded-xl bg-chat-canvas">
      <AppShell
        className="min-w-0 flex-1"
        sidebarCollapsed={collapsed}
        defaultSidebarPeek={peek}
        onSidebarCollapsedChange={setCollapsed}
        navigation={
          <NavigationButtons canGoBack canGoForward={false} onBack={() => undefined} onForward={() => undefined} />
        }
        sidebar={
          <SidebarContent>
            <ActivityByAttentionSample />
          </SidebarContent>
        }
        statusBar={<StatusBarDemo planned />}
        tabs={<SessionTabsDemo open={['idempotency', 'engineIpc']} />}
        titlebarActions={
          <SessionActions
            tools={<SessionMachine computer={computer} onOpen={() => setDetails(true)} />}
            inspector={
              <SessionInspector
                defaultOpen={initial}
                view={inspector}
                computer={computer}
                open={details}
                onOpenChange={setDetails}
              />
            }
            sidePanelOpen={false}
            onSidePanelOpenChange={() => undefined}
          />
        }
      >
        <Behind scene="ocean" inspectorOpen={details} className="flex-1" />
      </AppShell>
    </div>
  )
}

export const detailsFloat = defineFixture({ width: 1440, render: () => <Window details /> })
export const sidebarPeek = defineFixture({ width: 1440, render: () => <Window collapsed peek /> })
export const sidebarHandle = defineFixture({ width: 1440, render: () => <Window collapsed /> })
export const machineReconnecting = defineFixture({
  width: 1440,
  render: () => <Window computer={{ ...server, connection: 'reconnecting' }} />
})
