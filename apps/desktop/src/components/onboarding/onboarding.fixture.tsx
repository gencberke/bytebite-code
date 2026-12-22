// Approved design (GEN-82, 2026-11-21): the first run before the app opens. Fixed data; the
// screen layer wires the real provider checks and settings.
import { useState } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { Onboarding, type OnboardingBasicsValue } from './onboarding'
import {
  agentsChecking,
  agentsIncompatible,
  agentsNone,
  agentsOpenCodeOld,
  agentsPartly,
  agentsReady,
  agentsSigningIn,
  defaultBasics,
  removedAgents
} from './onboarding-samples'
import type { OnboardingAgentView, OnboardingRemovedAgentView, OnboardingStep } from './onboarding-view'

function OnboardingFixture({
  step: initialStep,
  agents: initialAgents = agentsReady,
  removed: initialRemoved = [],
  basics: initialBasics = defaultBasics,
  saveError
}: {
  step: OnboardingStep
  agents?: OnboardingAgentView[]
  removed?: OnboardingRemovedAgentView[]
  basics?: OnboardingBasicsValue
  /** Finishing cannot be saved, with this reason (GEN-245). */
  saveError?: string
}) {
  // Finishing starts the walk over, as a fresh first run.
  const [run, setRun] = useState(0)
  const [agents, setAgents] = useState(initialAgents)
  const [removed, setRemoved] = useState(initialRemoved)
  const [basics, setBasics] = useState(initialBasics)
  const patch = (id: string, change: Partial<OnboardingAgentView>) =>
    setAgents((current) => current.map((agent) => (agent.id === id ? { ...agent, ...change } : agent)))
  return (
    <div className="h-170 overflow-hidden rounded-md border">
      <Onboarding
        key={run}
        initialStep={run === 0 ? initialStep : 'welcome'}
        agents={agents}
        removedAgents={removed}
        agentActions={{
          onSignIn: async (id) => {
            patch(id, { signIn: { running: true, url: 'https://auth.example.com/oauth/authorize', error: null } })
            return undefined
          },
          onCancelSignIn: (id) => patch(id, { signIn: undefined }),
          onRemove: async (id) => {
            const agent = agents.find((candidate) => candidate.id === id)!
            setAgents(agents.filter((candidate) => candidate !== agent))
            setRemoved([...removed, { id, provider: agent.provider, maker: 'A coding agent' }])
            return undefined
          },
          onAdd: async (id) => {
            const agent = agentsReady.find((candidate) => candidate.id === id)!
            setRemoved(removed.filter((candidate) => candidate.id !== id))
            setAgents([...agents, agent])
            return undefined
          }
        }}
        basics={basics}
        onCheckAgain={() => {
          setAgents(agentsChecking)
          setTimeout(() => setAgents(agentsReady), 1200)
        }}
        onBasicsChange={setBasics}
        onFinish={async () => {
          if (saveError) return saveError
          setRun(run + 1)
          return undefined
        }}
      />
    </div>
  )
}

export const welcome = defineFixture({ width: 1100, render: () => <OnboardingFixture step="welcome" /> })
export const agentsCheckingFirst = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="agents" agents={agentsChecking} />
})
export const agentsAllReady = defineFixture({ width: 1100, render: () => <OnboardingFixture step="agents" /> })
export const agentsOneMissing = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="agents" agents={agentsPartly} />
})
export const agentsNoneReady = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="agents" agents={agentsNone} />
})
/** GEN-352: a sign-in runs on its own row, and two agents left the list. Pending owner review. */
export const agentsSigningInHere = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="agents" agents={agentsSigningIn} removed={removedAgents} />
})
/** GEN-352: every agent was removed. Pending owner review. */
export const agentsAllRemoved = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="agents" agents={[]} removed={removedAgents} />
})
export const agentsNeedsUpdate = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="agents" agents={agentsIncompatible} />
})
/** GEN-302: OpenCode older than the supported range. Pending owner review. */
export const agentsOpenCodeOldVersion = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="agents" agents={agentsOpenCodeOld} />
})
export const basics = defineFixture({ width: 1100, render: () => <OnboardingFixture step="basics" /> })

/** GEN-245: finishing could not be saved; the first run stays and says why. Pending owner review. */
export const basicsSaveFailed = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="basics" saveError="History write failed: disk I/O error" />
})
