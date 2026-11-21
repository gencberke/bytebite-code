// Approved design (GEN-82, 2026-11-21): the first run before the app opens. Fixed data; the
// screen layer wires the real provider checks and settings.
import { useState } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { Onboarding, type OnboardingBasicsValue } from './onboarding'
import {
  agentsChecking,
  agentsIncompatible,
  agentsNone,
  agentsPartly,
  agentsReady,
  defaultBasics
} from './onboarding-samples'
import type { OnboardingAgentView, OnboardingStep } from './onboarding-view'

function OnboardingFixture({
  step: initialStep,
  agents: initialAgents = agentsReady,
  basics: initialBasics = defaultBasics
}: {
  step: OnboardingStep
  agents?: OnboardingAgentView[]
  basics?: OnboardingBasicsValue
}) {
  // Finishing starts the walk over, as a fresh first run.
  const [run, setRun] = useState(0)
  const [agents, setAgents] = useState(initialAgents)
  const [basics, setBasics] = useState(initialBasics)
  return (
    <div className="h-170 overflow-hidden rounded-md border">
      <Onboarding
        key={run}
        initialStep={run === 0 ? initialStep : 'welcome'}
        agents={agents}
        basics={basics}
        onCheckAgain={() => {
          setAgents(agentsChecking)
          setTimeout(() => setAgents(agentsReady), 1200)
        }}
        onBasicsChange={setBasics}
        onFinish={() => setRun(run + 1)}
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
export const agentsNeedsUpdate = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="agents" agents={agentsIncompatible} />
})
export const basics = defineFixture({ width: 1100, render: () => <OnboardingFixture step="basics" /> })
