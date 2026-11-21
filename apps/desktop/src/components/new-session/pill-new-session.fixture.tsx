// Design (approved 2026-11-21): the New session canvas with the pill composer, the glow and the
// Turn hammerhead.
import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { gitProject, plainFolder } from './new-session-samples'
import { PillNewSession } from './pill-new-session'

/** A session view about the size of a laptop window's panel. */
function Frame({ children }: { children: ReactNode }) {
  return <div className="flex h-160 w-240 flex-col bg-chat-canvas">{children}</div>
}

export const gitProjectReady = defineFixture({
  render: () => (
    <Frame>
      <PillNewSession location={gitProject} />
    </Frame>
  )
})

export const folderWithoutGit = defineFixture({
  render: () => (
    <Frame>
      <PillNewSession location={plainFolder} instanceId="codex-personal" />
    </Frame>
  )
})
