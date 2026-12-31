// PLANNED (D-105, approved by the owner 2026-12-31): Session details are quiet glass over the scene.
// The app does not do this yet. Delete this preview when the card is built.
import { useState } from 'react'
import { AppShell } from '@/components/app-shell/app-shell'
import { NavigationButtons } from '@/components/app-shell/navigation-buttons'
import { SidebarContent } from '@/components/app-shell/sidebar-content'
import type { SceneStrength } from '@/components/brand/scene-backdrop'
import type { SceneId } from '@/components/brand/scenes'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { SessionInspector } from '@/components/session-inspector/session-inspector'
import { inspector } from '@/components/session-inspector/session-inspector-samples'
import { ActivityByAttentionSample } from '@/components/session-list/sidebar-samples'
import { SessionTabsDemo } from '@/components/session-tabs/session-tabs-demo'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import { bars, prompt } from '@/components/session-timeline/timeline-samples'
import { UserMessage } from '@/components/session-timeline/user-message'
import { StatusBarDemo } from '@/components/status-bar/status-bar-demo'
import { defineFixture } from '@/fixtures/define-fixture'
import { SessionActions } from './session-actions'
import { SessionScene } from './session-scene'
import { SessionView } from './session-view'
import { turns } from './turn-navigator-samples'

const noop = () => undefined

/** What `details-glass` in main.css becomes. The card is portalled, so the rules hang off the root. */
const approved = `
  :root:has([data-details-glass]) .details-glass {
    background-color: color-mix(in srgb, var(--panel) 64%, transparent);
    box-shadow: inset 0 1px 0 0 var(--glass-rim), var(--elevation-floating);
  }
  :root.dark:has([data-details-glass]) .details-glass {
    --muted-foreground: color-mix(in oklab, var(--foreground) var(--theme-quiet-glass-mix), var(--background));
  }
  @media (prefers-reduced-transparency: reduce) {
    :root:has([data-details-glass]) .details-glass { background-color: var(--panel); }
  }
`

function Window({ glass, scene = 'ocean', strength }: { glass?: boolean; scene?: SceneId; strength?: SceneStrength }) {
  const [details, setDetails] = useState(true)
  const [collapsed, setCollapsed] = useState(false)
  return (
    <div
      data-details-glass={glass || undefined}
      className="relative flex h-210 overflow-hidden rounded-xl bg-chat-canvas"
    >
      {glass ? <style>{approved}</style> : null}
      <AppShell
        className="min-w-0 flex-1"
        sidebarCollapsed={collapsed}
        onSidebarCollapsedChange={setCollapsed}
        navigation={<NavigationButtons canGoBack canGoForward={false} onBack={noop} onForward={noop} />}
        sidebar={
          <SidebarContent>
            <ActivityByAttentionSample />
          </SidebarContent>
        }
        statusBar={<StatusBarDemo planned />}
        tabs={<SessionTabsDemo open={['idempotency', 'engineIpc']} />}
        titlebarActions={
          <SessionActions
            inspector={<SessionInspector defaultOpen view={inspector} open={details} onOpenChange={setDetails} />}
            sidePanelOpen={false}
            onSidePanelOpenChange={noop}
          />
        }
      >
        <SessionScene view={{ scene, strength }} moving={false} inspectorOpen={details}>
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
      </AppShell>
    </div>
  )
}

/** Open one state at a time (`bare=1`): the card's styles reach the whole page. */
export const today = defineFixture({ width: 1440, render: () => <Window scene="orbit" strength="bold" /> })
/** The strongest scene, where the text has the most to compete with. */
export const approvedCard = defineFixture({ width: 1440, render: () => <Window glass scene="orbit" strength="bold" /> })
export const standardScene = defineFixture({ width: 1440, render: () => <Window glass /> })
