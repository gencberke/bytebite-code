// Provisional multi-Session states for the joint GEN-329 / GEN-366 / GEN-367 review.
import type { ReactNode } from 'react'
import { SessionScreen, settledTurns } from '@/components/app-shell/session-screen-demo'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { SessionView } from '@/components/session-view/session-view'
import { defineFixture } from '@/fixtures/define-fixture'
import { examples, SplitWorkspaceDemo } from './session-panes-demo'

const screen = (center: ReactNode) => <SessionScreen sidebar={<ProjectViewSample />} center={center} />

/** One conversation, with the half a dropped Session would take. */
export const splitPreview = defineFixture({
  width: 1280,
  render: () =>
    screen(
      <div data-split-preview="right" className="relative flex min-h-0 flex-1 flex-col">
        <SessionView timeline={settledTurns} composer={<ComposerDemo draft={examples[0].draft} />} />
      </div>
    )
})
export const twoDrafts = defineFixture({ width: 1280, render: () => screen(<SplitWorkspaceDemo />) })
export const twoTools = defineFixture({ width: 1280, render: () => screen(<SplitWorkspaceDemo tools />) })
/** Panes under 400px show the tools in place of the conversation. */
export const narrowTools = defineFixture({ width: 1014, render: () => screen(<SplitWorkspaceDemo tools />) })
