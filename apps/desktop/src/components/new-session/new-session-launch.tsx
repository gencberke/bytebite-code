import { ExclamationMarkCircleIcon } from '@/components/ui/icons'
import type { ReactNode } from 'react'
import { HammerheadArt } from '@/components/brand/hammerhead-art'
import type { LaunchLocationView } from './new-session-view'

type NewSessionLaunchProps = {
  location: LaunchLocationView
  composer: ReactNode
  /** Whether Git status is known. Defaults to the fixture behavior. */
  gitKnown?: boolean
  notice?: ReactNode
  /** The drawing above the greeting. Defaults to the ASCII hammerhead. */
  art?: ReactNode
  /** What fills the canvas behind everything. Defaults to the glow and its dot grid. */
  backdrop?: ReactNode
}

export const newSessionPlaceholder = 'Describe a task or ask a question'

/** The New session canvas. The composer owns the launch choices in its capsules. */
export function NewSessionLaunch({
  location,
  composer,
  gitKnown = true,
  notice,
  art,
  backdrop
}: NewSessionLaunchProps) {
  return (
    <div
      data-slot="new-session"
      className="relative isolate flex min-h-0 flex-1 flex-col overflow-y-auto px-3 text-chat-foreground"
    >
      <div aria-hidden="true" className="pointer-events-none absolute inset-0 -z-10">
        {backdrop ?? <div className="new-session-glow size-full" />}
      </div>
      <div className="mx-auto flex w-full max-w-4xl flex-1 flex-col justify-center gap-8 pt-12 pb-24">
        {art ?? <HammerheadArt size="hero" className="-mb-2 max-w-full self-center overflow-hidden" />}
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
  )
}
