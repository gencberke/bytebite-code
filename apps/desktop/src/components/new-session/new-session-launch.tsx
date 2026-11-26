import { ExclamationMarkCircleIcon } from '@/components/ui/icons'
import { useRef, useState, type ReactNode, type RefObject } from 'react'
import { HammerheadArt } from '@/components/brand/hammerhead-art'
import { OceanScene } from '@/components/brand/ocean-scene'
import type { LaunchLocationView } from './new-session-view'

type NewSessionLaunchProps = {
  location: LaunchLocationView
  composer: ReactNode
  /** Whether Git status is known. Defaults to the fixture behavior. */
  gitKnown?: boolean
  covered?: boolean
  notice?: ReactNode
  /**
   * What stands above the greeting. Defaults to open water, where ByteBite swims in the scene, or
   * the Turn sketch where the scene cannot be drawn.
   */
  art?: ReactNode
  /**
   * What fills the canvas behind everything, given the greeting and composer to keep clear of.
   * Defaults to the ocean scene, moving under the Motion setting, or the glow and its dot grid where it cannot be drawn.
   */
  backdrop?: (quiet: RefObject<HTMLElement | null>) => ReactNode
}

export const newSessionPlaceholder = 'Describe a task or ask a question'

/** The New session canvas. The composer owns the launch choices in its capsules. */
export function NewSessionLaunch({
  location,
  composer,
  gitKnown = true,
  covered = false,
  notice,
  art,
  backdrop
}: NewSessionLaunchProps) {
  const quiet = useRef<HTMLDivElement>(null)
  // Where the scene cannot be drawn, the glow and the Turn sketch it replaced come back (D-68).
  const [sceneDrawn, setSceneDrawn] = useState(true)
  return (
    <div
      data-slot="new-session"
      className="relative isolate flex min-h-0 flex-1 flex-col overflow-y-auto px-3 text-chat-foreground"
    >
      <div aria-hidden="true" className="pointer-events-none absolute inset-0 -z-10">
        {backdrop ? (
          backdrop(quiet)
        ) : (
          <OceanScene
            moving={!covered}
            quiet={quiet}
            fallback={<div className="new-session-glow size-full" />}
            onFallbackChange={(showing) => setSceneDrawn(!showing)}
          />
        )}
      </div>
      <div className="mx-auto flex w-full max-w-4xl flex-1 flex-col justify-center gap-8 pt-12 pb-24">
        {art ?? (
          // The same footprint with or without the sketch, so the greeting and composer never move
          // when the scene gives way or comes back, and the scene's quiet zone stays where they are.
          <div className="flex h-40 shrink-0 items-end justify-center">
            {sceneDrawn || backdrop ? null : <HammerheadArt size="hero" className="-mb-2 max-w-full overflow-hidden" />}
          </div>
        )}
        <div ref={quiet} className="flex flex-col gap-8">
          <div className="flex flex-col items-center gap-1 text-center">
            <p className="text-sm text-chat-foreground-faint">Welcome back</p>
            <h1 className="text-title font-medium text-chat-foreground-strong">What should we work on?</h1>
          </div>
          <div className="flex flex-col gap-2">
            {notice}
            {composer}
            {!gitKnown || location.git ? null : (
              <p className="flex items-center gap-1.5 px-4 text-xs text-chat-foreground-faint">
                <ExclamationMarkCircleIcon className="size-3.5 shrink-0" />
                This folder is not a Git repository, so turn changes and revert are unavailable.
              </p>
            )}
          </div>
        </div>
      </div>
    </div>
  )
}
