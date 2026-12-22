import { defineFixture } from '@/fixtures/define-fixture'
import { LaunchConnectionNotice } from './launch-connection'

function SetupFixture({ checking = false, none, error }: { checking?: boolean; none?: boolean; error?: string }) {
  return (
    <div className="bg-chat-canvas p-4">
      <LaunchConnectionNotice
        provider="Codex"
        none={none}
        checking={checking}
        error={error}
        onRefresh={() => {}}
        onOpenSettings={() => {}}
      />
    </div>
  )
}

export const checking = defineFixture({
  width: 680,
  render: () => <SetupFixture checking />
})
export const missingCli = defineFixture({
  width: 680,
  render: () => <SetupFixture error="Codex is not available. Install Codex and retry setup." />
})

/**
 * Codex is installed but signed out, in the engine's words. Owner approved (2026-11-20, GEN-130);
 * Open Settings added with GEN-245, pending owner review.
 */
export const signedOut = defineFixture({
  width: 680,
  render: () => <SetupFixture error="Codex is not signed in. Sign in from Settings → Providers, then retry setup." />
})

/** GEN-352: every provider was removed, so New session leads to adding one. Owner accepted 2026-12-22. */
export const noProvider = defineFixture({ width: 680, render: () => <SetupFixture none /> })
