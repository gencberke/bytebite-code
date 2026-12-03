// Pending proposal, GEN-289: not approved, nothing wired into the app. The surfaces that are not
// the conversation, drawn for the floating layout: Settings as a floating card over the dimmed
// app, the first run on the ocean scene, Session search as a palette and a confirmation dialog.
// Menus, popovers and dialogs keep their opaque `surface-floating` / dialog surface: they hold
// short decisions and must read the same over any art, so only the glass cards are translucent.
// The overlays are drawn inside the frame (`FloatingOverlay`) so the pictures show them at the
// window's size; in the app the Dialog primitive draws them.
import { useState } from 'react'
import { Onboarding } from '@/components/onboarding/onboarding'
import { agentsPartly, defaultBasics } from '@/components/onboarding/onboarding-samples'
import type { OnboardingStep } from '@/components/onboarding/onboarding-view'
import { sessions } from '@/components/session-list/session-list-samples'
import { SessionSearchPanel } from '@/components/session-search/session-search-panel'
import { searchSamples } from '@/components/session-search/session-search-samples'
import { SettingsDemo } from '@/components/settings/settings-demo'
import type { SettingsPageId } from '@/components/settings/settings-view'
import { Button } from '@/components/ui/button'
import { DialogFooter, DialogHeader } from '@/components/ui/dialog'
import { defineFixture } from '@/fixtures/define-fixture'
import { FloatingOverlay } from './floating-overlay'
import { FloatingScreenDemo, noop, settledTurns } from './floating-screen-demo'

const width = 1440

/** Settings (D-59) as one floating card over the dimmed, blurred app. */
function SettingsOverApp({ pageId }: { pageId: SettingsPageId }) {
  return (
    <FloatingScreenDemo
      timeline={settledTurns}
      composer={{}}
      overlay={
        <FloatingOverlay>
          <div className="settings-window w-(--settings-window-width)">
            <SettingsDemo floating pageId={pageId} />
          </div>
        </FloatingOverlay>
      }
    />
  )
}

export const settingsGeneral = defineFixture({ width, render: () => <SettingsOverApp pageId="general" /> })
export const settingsAppearance = defineFixture({ width, render: () => <SettingsOverApp pageId="appearance" /> })
export const settingsProviders = defineFixture({ width, render: () => <SettingsOverApp pageId="providers" /> })
export const settingsUsage = defineFixture({ width, render: () => <SettingsOverApp pageId="usage" /> })

/** The first run (GEN-82) on the ocean scene: its steps in one floating card. */
function FirstRun({ step }: { step: OnboardingStep }) {
  const [basics, setBasics] = useState(defaultBasics)
  return (
    <div className="relative h-225 overflow-hidden rounded-xl">
      <Onboarding
        floating
        sceneMoment={0}
        initialStep={step}
        agents={agentsPartly}
        basics={basics}
        onCheckAgain={noop}
        onBasicsChange={setBasics}
        onFinish={noop}
      />
    </div>
  )
}

export const firstRunWelcome = defineFixture({ width, render: () => <FirstRun step="welcome" /> })
/** One agent ready, one not installed: its command and Copy, then Check again. */
export const firstRunAgents = defineFixture({ width, render: () => <FirstRun step="agents" /> })
export const firstRunBasics = defineFixture({ width, render: () => <FirstRun step="basics" /> })

/** Session search as the palette under the window bar, with search connected (⌘K). */
function SearchPalette() {
  const [query, setQuery] = useState('reader')
  return (
    <FloatingOverlay align="top">
      <div
        role="dialog"
        aria-label="Search sessions"
        className="w-full max-w-xl overflow-hidden rounded-xl border bg-popover text-popover-foreground shadow-floating"
      >
        <SessionSearchPanel query={query} onQueryChange={setQuery} results={searchSamples(query)} onOpen={noop} />
      </div>
    </FloatingOverlay>
  )
}

export const searchPalette = defineFixture({
  width,
  render: () => <FloatingScreenDemo searchConnected timeline={settledTurns} composer={{}} overlay={<SearchPalette />} />
})

/** A confirmation over the app: Delete from the Session menu, the dialog recipe unchanged. */
function DeleteSessionConfirmation() {
  const title = sessions.idempotency.title
  return (
    <FloatingOverlay>
      <div
        role="alertdialog"
        aria-labelledby="delete-session-title"
        className="grid w-full max-w-md gap-4 rounded-xl border bg-popover p-6 text-popover-foreground shadow-floating"
      >
        <DialogHeader>
          <h2 id="delete-session-title" className="text-row leading-snug font-medium text-balance">
            Delete “{title}”?
          </h2>
          <p className="text-row text-pretty text-muted-foreground">
            The session and its history will be permanently removed from ByteBite Code. Workspace files and the provider
            conversation will remain.
          </p>
        </DialogHeader>
        <DialogFooter>
          <Button variant="ghost">Cancel</Button>
          <Button variant="destructive">Delete</Button>
        </DialogFooter>
      </div>
    </FloatingOverlay>
  )
}

export const deleteSessionDialog = defineFixture({
  width,
  render: () => <FloatingScreenDemo timeline={settledTurns} composer={{}} overlay={<DeleteSessionConfirmation />} />
})
