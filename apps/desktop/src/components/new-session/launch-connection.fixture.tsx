import { useState } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { LaunchConnection } from './launch-connection'
import { readySetup, unconfiguredSetup } from './provider-setup-samples'
import type { ProviderSetupView } from './provider-setup-view'

function SetupFixture({ view, expanded }: { view: ProviderSetupView; expanded?: boolean }) {
  const [workspace, setWorkspace] = useState(view.workspace)
  return (
    <div className="bg-chat-canvas p-4">
      <LaunchConnection
        view={view}
        workspace={workspace}
        onWorkspaceChange={setWorkspace}
        onRefresh={() => {}}
        defaultExpanded={expanded}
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
export const missingCli = defineFixture({
  width: 680,
  render: () => (
    <SetupFixture view={{ ...unconfiguredSetup, error: 'Codex is not available. Install Codex and retry setup.' }} />
  )
})
