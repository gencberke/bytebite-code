import { useState } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { LaunchConnection } from './launch-connection'
import { readySetup, unconfiguredSetup } from './provider-setup-samples'
import type { ProviderSetupView } from './provider-setup-view'

function SetupFixture({ view, expanded, managed }: { view: ProviderSetupView; expanded?: boolean; managed?: boolean }) {
  const [workspace, setWorkspace] = useState(view.workspace)
  return (
    <div className="bg-chat-canvas p-4">
      <LaunchConnection
        view={view}
        workspace={workspace}
        onWorkspaceChange={setWorkspace}
        onRefresh={() => {}}
        defaultExpanded={expanded}
        managed={managed}
      />
    </div>
  )
}

export const unconfigured = defineFixture({ width: 680, render: () => <SetupFixture view={unconfiguredSetup} /> })
export const checking = defineFixture({
  width: 680,
  render: () => <SetupFixture view={{ ...unconfiguredSetup, checking: true }} />
})
export const ready = defineFixture({ width: 680, render: () => <SetupFixture view={readySetup} /> })
export const readyDetailsOpen = defineFixture({
  width: 680,
  render: () => <SetupFixture view={readySetup} expanded />
})
export const managedDetailsOpen = defineFixture({
  width: 768,
  render: () => <SetupFixture view={{ ...readySetup, workspace: '', mode: 'Accept edits' }} expanded managed />
})
export const missingCli = defineFixture({
  width: 680,
  render: () => (
    <SetupFixture view={{ ...unconfiguredSetup, error: 'Codex is not available. Install Codex and retry setup.' }} />
  )
})

/** Codex is installed but signed out, in the engine's words. Owner approved (2026-11-20, GEN-130). */
export const signedOut = defineFixture({
  width: 680,
  render: () => (
    <SetupFixture
      view={{ ...unconfiguredSetup, error: 'Codex is not signed in. Sign in with the Codex CLI, then retry setup.' }}
    />
  )
})
