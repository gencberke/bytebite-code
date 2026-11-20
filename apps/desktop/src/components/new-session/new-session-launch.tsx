import { CircleAlert } from 'lucide-react'
import type { ReactNode } from 'react'
import { HammerheadArt } from '@/components/brand/hammerhead-art'
import type { LaunchLocationView } from './new-session-view'

type NewSessionLaunchProps = {
  location: LaunchLocationView
  /** The launch pickers: project, provider instance, workspace. */
  controls: ReactNode
  composer: ReactNode
  /** Whether Git status is known. Defaults to the fixture behavior. */
  gitKnown?: boolean
  notice?: ReactNode
}

/**
 * The empty session view (orca-screens.md, answer 8): the launch choices sit above the
 * composer, and sending the first message starts the session with them. After Capy it has no
 * visible title: the app's hammerhead rises, faint, above the launch controls, and the composer
 * floats a little above the canvas's middle.
 */
export function NewSessionLaunch({ location, controls, composer, gitKnown = true, notice }: NewSessionLaunchProps) {
  return (
    <div data-slot="new-session" className="flex min-h-0 flex-1 flex-col overflow-y-auto px-3 text-chat-foreground">
      <div className="mx-auto flex w-full max-w-(--chat-content-max-width) flex-1 flex-col justify-center gap-3 pt-12 pb-24">
        <h1 className="sr-only">New session</h1>
        {/* In the column, above the launch controls, so it never passes behind a control. */}
        <HammerheadArt size="hero" className="mb-6 self-center" />
        <div className="flex flex-wrap items-center gap-1.5">{controls}</div>
        {notice}
        {composer}
        {!gitKnown || location.git ? null : (
          <p className="flex items-center gap-1.5 px-1 text-xs text-chat-foreground-faint">
            <CircleAlert className="size-3.5 shrink-0" />
            This folder is not a Git repository, so turn changes and revert are unavailable.
          </p>
        )}
      </div>
    </div>
  )
}
