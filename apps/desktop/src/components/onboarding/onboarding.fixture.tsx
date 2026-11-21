// Pending design (GEN-82): the first run before the app opens. Fixed data; the screen layer
// wires the real provider checks and settings.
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
  const [step, setStep] = useState(initialStep)
  const [agents, setAgents] = useState(initialAgents)
  const [basics, setBasics] = useState(initialBasics)
  return (
    <div className="h-170 overflow-hidden rounded-md border">
      <Onboarding
        step={step}
        agents={agents}
        basics={basics}
        onStepChange={setStep}
        onCheckAgain={() => {
          setAgents(agentsChecking)
          setTimeout(() => setAgents(agentsReady), 1200)
        }}
        onBasicsChange={setBasics}
        onFinish={() => setStep('welcome')}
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
