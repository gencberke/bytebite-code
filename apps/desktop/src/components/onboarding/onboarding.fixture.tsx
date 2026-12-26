// The first run before the app opens. The owner accepted these screens on 2026-12-22
// (GEN-355). Fixed data; the screen layer wires the real provider checks and settings.
import { useEffect, useRef, useState } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { sampleRemote } from '@/components/remote/remote-samples'
import type { RemoteView } from '@/components/remote/remote-view'
import { cn } from '@/lib/class-names'
import { AccountStep } from './account-step'
import { Onboarding, StillSea, type OnboardingBasicsValue } from './onboarding'
import {
  agentsAllNeedWork,
  agentsChecking,
  agentsIncompatible,
  agentsInstalling,
  agentsNone,
  agentsOpenCodeOld,
  agentsPartly,
  agentsReady,
  agentsSigningIn,
  agentsTroubled,
  defaultBasics,
  removedAgents
} from './onboarding-samples'
import type { OnboardingAgentView, OnboardingRemovedAgentView, OnboardingStep } from './onboarding-view'

const accountNew: RemoteView = { ...sampleRemote, stage: 'signIn', username: undefined }

function OnboardingFixture({
  step: initialStep,
  agents: initialAgents = agentsReady,
  removed: initialRemoved = [],
  basics: initialBasics = defaultBasics,
  account = accountNew,
  saveError,
  small = false
}: {
  step: OnboardingStep
  agents?: OnboardingAgentView[]
  removed?: OnboardingRemovedAgentView[]
  basics?: OnboardingBasicsValue
  account?: RemoteView
  /** Finishing cannot be saved, with this reason (GEN-245). */
  saveError?: string
  /** The smallest window the app allows, 600 px high. */
  small?: boolean
}) {
  // Finishing starts the walk over, as a fresh first run.
  const [run, setRun] = useState(0)
  const [agents, setAgents] = useState(initialAgents)
  const [removed, setRemoved] = useState(initialRemoved)
  const [basics, setBasics] = useState(initialBasics)
  const patch = (id: string, change: Partial<OnboardingAgentView>) =>
    setAgents((current) => current.map((agent) => (agent.id === id ? { ...agent, ...change } : agent)))
  // The reason shows once finishing was tried.
  const frame = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (saveError) frame.current?.querySelector<HTMLButtonElement>('footer button:last-child')?.click()
  }, [saveError])
  return (
    <div ref={frame} className={cn('overflow-hidden rounded-md border', small ? 'h-150' : 'h-170')}>
      <Onboarding
        key={run}
        initialStep={run === 0 ? initialStep : 'welcome'}
        agents={agents}
        removedAgents={removed}
        renderAccount={(step) => <AccountStep view={account} {...step} />}
        agentActions={{
          onInstall: async (id) => {
            patch(id, { install: { running: true, error: null } })
            return undefined
          },
          onCancelInstall: (id) => patch(id, { install: undefined }),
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
/** GEN-352: a sign-in runs on its own row, and two agents left the list. Owner accepted 2026-12-22. */
export const agentsSigningInHere = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="agents" agents={agentsSigningIn} removed={removedAgents} />
})
/** GEN-352: every agent was removed. Owner accepted 2026-12-22. */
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
/** Agents the app installs itself. Pending owner review. */
export const agentsInstallingHere = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="agents" agents={agentsInstalling} />
})
/** The optional account step, from a new account to a connected computer. Pending owner review. */
export const accountCreate = defineFixture({ width: 1100, render: () => <OnboardingFixture step="account" /> })
export const accountRecovery = defineFixture({
  width: 1100,
  render: () => (
    <OnboardingFixture
      step="account"
      account={{ ...sampleRemote, stage: 'name', recovery: 'K7QF-2MTR-9XWB-4HNC-P8VD' }}
    />
  )
})
export const accountName = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="account" account={{ ...sampleRemote, stage: 'name' }} />
})
export const accountAddPhone = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="account" account={{ ...sampleRemote, stage: 'add', devices: [] }} />
})
export const accountConnected = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="account" account={sampleRemote} />
})
export const accountSmallWindow = defineFixture({
  width: 800,
  render: () => <OnboardingFixture step="account" small />
})
export const basics = defineFixture({ width: 1100, render: () => <OnboardingFixture step="basics" /> })

/** GEN-245: finishing could not be saved; the first run stays and says why. Pending owner review. */
export const basicsSaveFailed = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="basics" saveError="History write failed: disk I/O error" />
})

/** GEN-355: the smallest window with the most to say; the content scrolls and the way on stays. */
export const agentsSmallWindow = defineFixture({
  width: 800,
  render: () => <OnboardingFixture step="agents" agents={agentsAllNeedWork} small />
})
/** GEN-355: a sign-in and a check that failed, and one the provider rejected. */
export const agentsTrouble = defineFixture({
  width: 1100,
  render: () => <OnboardingFixture step="agents" agents={agentsTroubled} />
})
/** GEN-355: beside the steps where WebGL 2 is missing, at the default window's width and the smallest one's. */
export const withoutOcean = defineFixture({
  width: 752,
  render: () => (
    <div className="surface-panel h-170 overflow-hidden">
      <StillSea />
    </div>
  )
})
export const withoutOceanNarrow = defineFixture({
  width: 272,
  render: () => (
    <div className="surface-panel h-150 overflow-hidden">
      <StillSea />
    </div>
  )
})
