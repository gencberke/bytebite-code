import { ExclamationMarkCircleIcon } from '@/components/ui/icons'
import { useRef, useState, type ReactNode, type RefObject } from 'react'
import { HammerheadArt } from '@/components/brand/hammerhead-art'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import {
  SceneBackdrop,
  type SceneBehindText,
  type SceneMovement,
  type SceneStrength
} from '@/components/brand/scene-backdrop'
import type { Scene } from '@/components/brand/scene-definition'
import type { SceneId } from '@/components/brand/scenes'
import { HeadlineLink } from './headline-link'
import type { LaunchLocationView } from './new-session-view'
import type { HeadlineLead } from './workspace-picker'

type NewSessionLaunchProps = {
  location: LaunchLocationView
  composer: ReactNode
  /** Whether Git status is known. Defaults to the fixture behavior. */
  gitKnown?: boolean
  covered?: boolean
  notice?: ReactNode
  actions?: ReactNode
  /**
   * What stands above the greeting. Defaults to open water, where ByteBite swims in the scene, or
   * the Turn sketch where the scene cannot be drawn.
   */
  art?: ReactNode
  /**
   * What fills the canvas behind everything, given the greeting and composer to keep clear of.
   * Defaults to `scene`, moving under the Motion setting, or the glow and its dot grid where it cannot be drawn.
   */
  backdrop?: (quiet: RefObject<HTMLElement | null>) => ReactNode
  /** The scene chosen in Appearance; the ocean without one. With `none` the canvas stays plain. */
  scene?: SceneId | Scene | 'none'
  sceneMovement?: SceneMovement
  sceneStrength?: SceneStrength
  sceneBehindText?: SceneBehindText
  /**
   * Where the Session will work, as the Project picker's headline word (GEN-290), which the
   * composer then does not repeat. Without it the headline asks only "What should we work on?"
   * and the composer holds the place.
   */
  place?: ReactNode
  /** With `place`, in a Git folder: the branch picker's headline word, quieter, after the place. */
  checkout?: ReactNode
  /** The word before `checkout`: "on main", or "using a new worktree from main" (GEN-74). */
  checkoutLead?: HeadlineLead
  /** Sessions that wait for the user: the greeting says so and opens the next one. */
  waiting?: { count: number; onOpen: () => void }
}

export const newSessionPlaceholder = 'Describe a task or ask a question'

/**
 * The New session canvas. The headline names the place and the branch and opens their pickers;
 * without them, the composer owns the launch choices in its capsules.
 */
export function NewSessionLaunch({
  location,
  composer,
  gitKnown = true,
  covered = false,
  notice,
  actions,
  art,
  backdrop,
  scene,
  sceneMovement,
  sceneStrength,
  sceneBehindText,
  place,
  checkout,
  checkoutLead = 'on',
  waiting
}: NewSessionLaunchProps) {
  const quiet = useRef<HTMLDivElement>(null)
  // Where the scene cannot be drawn, the glow and the Turn sketch it replaced come back (D-68).
  const [sceneDrawn, setSceneDrawn] = useState(true)
  return (
    <div
      data-slot="new-session"
      data-text-area="conversation"
      className="relative isolate flex min-h-0 flex-1 flex-col overflow-y-auto px-3 text-chat-foreground"
    >
      <div aria-hidden="true" className="pointer-events-none absolute inset-0 -z-10">
        {backdrop ? (
          backdrop(quiet)
        ) : scene === 'none' ? null : (
          <SceneBackdrop
            scene={scene}
            moving={!covered}
            movement={sceneMovement}
            strength={sceneStrength}
            behindText={sceneBehindText}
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
            {sceneDrawn || backdrop || scene === 'none' ? null : (
              <HammerheadArt size="hero" className="-mb-2 max-w-full overflow-hidden" />
            )}
          </div>
        )}
        <div ref={quiet} className="flex flex-col gap-8">
          <div className="flex flex-col items-center gap-1 text-center">
            <p className="text-sm text-chat-foreground-faint">
              {waiting?.count ? (
                <>
                  <HeadlineLink
                    onClick={waiting.onOpen}
                    className="overflow-visible text-chat-foreground underline-offset-4"
                  >
                    {waiting.count === 1 ? '1 session needs you' : `${waiting.count} sessions need you`}
                  </HeadlineLink>{' '}
                  <ShortcutHint id="next-waiting" className="text-xs" />
                </>
              ) : (
                'Welcome back'
              )}
            </p>
            <h1 className="text-title font-medium text-balance text-chat-foreground-strong">
              {place ? (
                <LaunchQuestion location={location} place={place} checkout={checkout} checkoutLead={checkoutLead} />
              ) : (
                'What should we work on?'
              )}
            </h1>
          </div>
          <div className="flex flex-col gap-2">
            {notice}
            {composer}
            {actions ? <div className="flex flex-wrap items-center justify-center gap-1">{actions}</div> : null}
            {!gitKnown || location.git || !hasFolder(location) ? null : (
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

/** A folder is chosen: a managed workspace's comes on first send, and none may be chosen yet. */
function hasFolder(location: LaunchLocationView) {
  return location.kind === 'project' || (!location.managed && location.path !== '')
}

/**
 * The headline's question with the place in it: "What should we work on in ledger-api on main?",
 * the branch part quieter. Without a Project it asks "…without a project?", and before any folder
 * is chosen the choice follows the question.
 */
function LaunchQuestion({
  location,
  place,
  checkout,
  checkoutLead
}: {
  location: LaunchLocationView
  place: ReactNode
  checkout?: ReactNode
  checkoutLead: HeadlineLead
}) {
  if (location.kind === 'folder' && !location.managed && !location.path) return <>What should we work on? {place}</>
  return (
    <>
      What should we work on {location.kind === 'folder' && location.managed ? null : 'in '}
      {place}
      {checkout ? (
        <span className="font-normal text-chat-foreground-faint">
          {' '}
          {checkoutLead} {checkout}
        </span>
      ) : null}
      ?
    </>
  )
}
