import { useState } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { ProviderSetup } from './provider-setup'
import { readySetup, unconfiguredSetup } from './provider-setup-samples'
import type { ProviderSetupView } from './provider-setup-view'

function SetupFixture({ view }: { view: ProviderSetupView }) {
  const [workspace, setWorkspace] = useState(view.workspace)
  return (
    <div className="bg-chat-canvas p-4">
      <ProviderSetup
        view={view}
        workspace={workspace}
        onWorkspaceChange={setWorkspace}
        onBrowse={() => {}}
        onRefresh={() => {}}
        onModelChange={() => {}}
        onEffortChange={() => {}}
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
export const missingCli = defineFixture({
  width: 680,
  render: () => (
    <SetupFixture view={{ ...unconfiguredSetup, error: 'Codex is not available. Install Codex and retry setup.' }} />
  )
})
