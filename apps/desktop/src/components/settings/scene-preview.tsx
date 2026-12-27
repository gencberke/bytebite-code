import { useRef } from 'react'
import { useElementWidth } from '@/components/app-shell/panel-sizing'
import {
  behindTextShown,
  SceneBackdrop,
  type SceneBehindText,
  type SceneMovement,
  type SceneStrength
} from '@/components/brand/scene-backdrop'
import type { Scene } from '@/components/brand/scene-definition'
import type { SceneId } from '@/components/brand/scenes'

export type SceneSurface = 'launch' | 'session'

/** The size of the window the preview shows, before it is scaled to the page. */
const WINDOW = { width: 1200, height: 500 }

/**
 * The window as the current choices draw it, scaled down: the live scene behind New session's
 * greeting or behind a conversation. The scene is the app's own, so every choice shows at once.
 */
export function ScenePreview({
  surface,
  scene,
  movement,
  strength,
  behindText
}: {
  surface: SceneSurface
  /** Absent where this surface shows no scene. */
  scene?: SceneId | Scene
  movement: SceneMovement
  strength: SceneStrength
  behindText: SceneBehindText
}) {
  const frame = useRef<HTMLDivElement>(null)
  const quiet = useRef<HTMLDivElement>(null)
  const width = useElementWidth(frame)
  const zoom = width ? width / WINDOW.width : undefined
  return (
    <div
      ref={frame}
      role="img"
      aria-label={surface === 'launch' ? 'Preview of New session' : 'Preview of a session'}
      data-slot="scene-preview"
      style={{ aspectRatio: `${WINDOW.width} / ${WINDOW.height}` }}
      className="relative isolate w-full overflow-hidden rounded-lg bg-chat-canvas"
    >
      {zoom ? (
        <>
          {scene ? (
            <div className="absolute inset-0 -z-10">
              <SceneBackdrop
                key={surface}
                scene={scene}
                moving
                movement={movement}
                strength={strength}
                behindText={behindText}
                quiet={quiet}
                sides={surface === 'session' && !behindTextShown(behindText)}
                moment={0}
                zoom={zoom}
              />
            </div>
          ) : null}
          <div
            key={surface}
            aria-hidden="true"
            style={{ ...WINDOW, transform: `scale(${zoom})` }}
            className="absolute top-0 left-0 flex origin-top-left flex-col items-center select-none"
          >
            {surface === 'launch' ? (
              <div className="flex w-full max-w-4xl flex-1 flex-col justify-end pb-12">
                <div ref={quiet} className="flex flex-col gap-8">
                  <div className="flex flex-col items-center gap-1 text-center">
                    <p className="text-sm text-chat-foreground-faint">Welcome back</p>
                    <p className="text-title font-medium text-chat-foreground-strong">What should we work on?</p>
                  </div>
                  <ComposerOutline />
                </div>
              </div>
            ) : (
              <>
                {/* As in a conversation, the column runs past the top and bottom of the view. */}
                <div
                  ref={quiet}
                  className="absolute inset-x-0 -inset-y-full mx-auto max-w-(--chat-content-max-width)"
                />
                <div className="relative flex w-full max-w-(--chat-content-max-width) flex-1 flex-col justify-end gap-4 pb-6 text-reading text-chat-foreground">
                  <p className="max-w-4/5 self-end rounded-xl bg-chat-user-surface px-3 py-2 text-chat-foreground-strong">
                    Why does the retry test fail now and then?
                  </p>
                  <p>
                    The test waits a fixed 200 ms for the second attempt. On a busy machine the attempt starts later
                    than that, so the test reads the count too early and sees one request instead of two.
                  </p>
                  <p>
                    I replaced the wait with a check that follows the queue itself. It passed 200 runs in a row, and the
                    whole suite finishes a little sooner because nothing sleeps any more.
                  </p>
                  <p>The same fixed wait appears in two other tests. I left those alone and listed them below.</p>
                  <ComposerOutline />
                </div>
              </>
            )}
          </div>
        </>
      ) : null}
    </div>
  )
}

/** The composer's place and surface, without its controls. */
function ComposerOutline() {
  return (
    <div className="surface-glass h-28 w-full rounded-composer bg-popover px-4 py-3 text-reading text-chat-foreground-faint">
      Message ByteBite Code
    </div>
  )
}
