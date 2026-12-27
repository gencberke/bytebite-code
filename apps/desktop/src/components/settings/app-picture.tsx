import { useRef } from 'react'
import { useElementWidth } from '@/components/app-shell/panel-sizing'
import { SceneBackdrop, type SceneStrength } from '@/components/brand/scene-backdrop'
import type { Scene } from '@/components/brand/scene-definition'
import type { SceneId } from '@/components/brand/scenes'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { UserMessage } from '@/components/session-timeline/user-message'
import { ArrowUpIcon } from '@/components/ui/icons'
import { defaultSessionCards } from '@/lib/session-card-layout'
import { SidebarExamples } from './sidebar-examples'

/** The size of the window the picture shows, before it is scaled to the page. */
const WINDOW = { width: 1240, height: 500 }
const SIDEBAR = 280

const reply = `The test waits a fixed 200 ms. On a busy machine the second attempt starts later, so it reads the count too early. See [the queue](src/queue.rs) and the \`Backoff\` type.

\`\`\`rust
while queue.pending() > 0 {
    queue.settled().await;
}
\`\`\`

It now follows the queue itself and passed 200 runs in a row.`

/**
 * The app as the current Appearance draws it, scaled down: the sidebar, a conversation with code and
 * the scene. Colors, fonts and sizes come from the root, as they do in the app itself.
 */
export function AppPicture({ scene, strength }: { scene?: SceneId | Scene; strength: SceneStrength }) {
  const frame = useRef<HTMLDivElement>(null)
  const column = useRef<HTMLDivElement>(null)
  const width = useElementWidth(frame)
  const zoom = width ? width / WINDOW.width : undefined
  return (
    <div
      ref={frame}
      role="img"
      aria-label="Preview of the app"
      data-slot="app-picture"
      style={{ aspectRatio: `${WINDOW.width} / ${WINDOW.height}` }}
      // ui-check-ignore box: the edge of the pictured window, whose tone is the page's own
      className="relative isolate w-full overflow-hidden rounded-lg border bg-chat-canvas"
    >
      {zoom ? (
        <>
          {scene ? (
            // Unscaled, as on the Scene page: the scene draws whole characters at the picture's size.
            <div style={{ left: SIDEBAR * zoom }} className="absolute inset-y-0 right-0 -z-10">
              <SceneBackdrop
                scene={scene}
                strength={strength}
                quiet={column}
                behindText="faded"
                moment={0}
                zoom={zoom}
              />
            </div>
          ) : null}
          <div
            inert
            aria-hidden="true"
            style={{ ...WINDOW, transform: `scale(${zoom})` }}
            className="absolute top-0 left-0 flex origin-top-left select-none"
          >
            <div
              style={{ width: SIDEBAR }}
              data-color-area="sidebar"
              className="flex shrink-0 flex-col bg-sidebar px-2 pt-3 text-sidebar-foreground"
            >
              <SidebarExamples view="activity" cards={defaultSessionCards} />
            </div>
            <div data-text-area="conversation" className="relative min-w-0 flex-1 px-6">
              <div
                ref={column}
                className="relative mx-auto flex h-full max-w-160 flex-col justify-end gap-4 pb-4 text-chat-foreground"
              >
                <UserMessage
                  message={{
                    text: 'Why does the retry test fail now and then?',
                    timeLabel: '2:14 PM',
                    delivery: 'sent'
                  }}
                />
                <AssistantMessage message={{ text: reply, timeLabel: '2:14 PM' }} />
                <div className="surface-glass flex w-full items-center gap-2 rounded-composer bg-popover p-1 pl-4 text-reading text-chat-foreground-strong">
                  <span className="flex-1">Fix the other two tests as well</span>
                  <span className="flex size-control-lg items-center justify-center rounded-full bg-primary text-primary-foreground">
                    <ArrowUpIcon className="size-5" />
                  </span>
                </div>
              </div>
            </div>
          </div>
        </>
      ) : null}
    </div>
  )
}
