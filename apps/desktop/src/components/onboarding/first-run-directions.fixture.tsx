// Pending design exploration (2026-12-22): two layouts for the first run over New session's ocean
// scene. Not built into the app; the owner chooses one, which then replaces `onboarding.tsx`'s look
// and retires this file. What the steps do stays as GEN-352 built it.
import { useRef, useState, type ReactNode, type RefObject } from 'react'
import { WindowControlsInset } from '@/components/app-shell/window-controls-inset'
import { OceanScene } from '@/components/brand/ocean-scene'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { CommandToCopy, SignInPageLink } from '@/components/settings/provider-parts'
import { SettingsChoice } from '@/components/settings/settings-rows'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import {
  ArrowRightIcon,
  ArrowRotateCwIcon,
  CheckCircleIcon,
  CircleDashedIcon,
  ExclamationMarkCircleIcon,
  ExternalLinkIcon,
  PlusIcon,
  XIcon
} from '@/components/ui/icons'
import { PendingIcon } from '@/components/ui/pending-icon'
import { defineFixture } from '@/fixtures/define-fixture'
import { cn } from '@/lib/class-names'
import { agentsNone, agentsReady, agentsSigningIn, defaultBasics, removedAgents } from './onboarding-samples'
import {
  agentCanStart,
  onboardingSteps,
  type OnboardingAgentView,
  type OnboardingRemovedAgentView,
  type OnboardingStep
} from './onboarding-view'
import { agentStatusLabel } from './onboarding-wording'

type Layout = 'centered' | 'split'

const stepTitle: Record<OnboardingStep, string> = {
  welcome: 'Welcome to ByteBite Code',
  agents: 'Set up your agents',
  basics: 'Make it yours'
}
const stepLead: Record<OnboardingStep, string> = {
  welcome: 'Direct your coding agents from one window.',
  agents: 'One ready agent is enough to start. Removing one uninstalls nothing.',
  basics: 'You can change all of this later in Settings.'
}
const stepName: Record<OnboardingStep, string> = { welcome: 'Welcome', agents: 'Agents', basics: 'Basics' }

function FirstRunDirection({
  layout,
  step: initialStep,
  agents = agentsReady,
  removed = []
}: {
  layout: Layout
  step: OnboardingStep
  agents?: OnboardingAgentView[]
  removed?: OnboardingRemovedAgentView[]
}) {
  const [step, setStep] = useState(initialStep)
  const quiet = useRef<HTMLDivElement>(null)
  const index = onboardingSteps.indexOf(step)
  const move = (by: number) => setStep(onboardingSteps[index + by] ?? step)
  const ready = agents.some(agentCanStart)
  const actions = (
    <>
      {step === 'welcome' ? null : (
        <Button variant="ghost" onClick={() => move(-1)}>
          Back
        </Button>
      )}
      <Button
        size={step === 'welcome' ? 'lg' : 'default'}
        variant={step === 'agents' && !ready ? 'secondary' : 'default'}
        onClick={() => move(1)}
      >
        {step === 'welcome'
          ? 'Get started'
          : step === 'basics'
            ? 'Start using ByteBite Code'
            : ready
              ? 'Continue'
              : 'Continue without an agent'}
        {step === 'agents' ? null : <ArrowRightIcon />}
      </Button>
    </>
  )
  const content =
    step === 'agents' ? <Agents agents={agents} removed={removed} /> : step === 'basics' ? <Basics /> : null
  const Body = layout === 'centered' ? Centered : Split
  return (
    <div className="h-170 overflow-hidden rounded-md border">
      <div className="flex h-full min-h-0 flex-col bg-sidebar text-sidebar-foreground">
        <header className="flex h-bar shrink-0 items-center px-2">
          <WindowControlsInset />
        </header>
        <div className="flex min-h-0 flex-1 px-2 pb-2">
          <main className="surface-panel relative isolate flex min-w-0 flex-1 overflow-hidden text-foreground">
            <Body step={step} actions={actions} quiet={quiet}>
              {content}
            </Body>
          </main>
        </div>
      </div>
    </div>
  )
}

type BodyProps = {
  step: OnboardingStep
  actions: ReactNode
  quiet: RefObject<HTMLDivElement | null>
  children: ReactNode
}

function Sea({ quiet }: { quiet?: RefObject<HTMLDivElement | null> }) {
  return <OceanScene moving moment={0} quiet={quiet} fallback={<div className="new-session-glow size-full" />} />
}

/** A: New session's own composition. The sea surrounds one centered column. */
function Centered({ step, actions, quiet, children }: BodyProps) {
  return (
    <>
      <div aria-hidden="true" className="pointer-events-none absolute inset-0 -z-10">
        <Sea quiet={quiet} />
      </div>
      <div className="flex min-w-0 flex-1 flex-col overflow-y-auto px-6 py-8">
        <div ref={quiet} className="m-auto flex w-full max-w-lg flex-col gap-6">
          <Heading step={step} className="items-center text-center" />
          {children}
          <div className="flex items-center justify-center gap-2">{actions}</div>
          <StepDots step={step} />
        </div>
      </div>
    </>
  )
}

/** B: the steps on the left at full height, the sea open beside them. */
function Split({ step, actions, children }: BodyProps) {
  return (
    <>
      <div className="flex w-full max-w-lg min-w-0 shrink-0 flex-col overflow-y-auto px-8 py-8">
        <ol className="flex gap-4 text-xs">
          {onboardingSteps.map((candidate) => (
            <li
              key={candidate}
              aria-current={candidate === step ? 'step' : undefined}
              className={candidate === step ? 'font-medium text-foreground' : 'text-muted-foreground'}
            >
              {stepName[candidate]}
            </li>
          ))}
        </ol>
        <div className="my-auto flex flex-col gap-6 py-8">
          <Heading step={step} />
          {children}
          {step === 'welcome' ? <div>{actions}</div> : null}
        </div>
        {step === 'welcome' ? null : <div className="flex items-center justify-between gap-2">{actions}</div>}
      </div>
      <div aria-hidden="true" className="pointer-events-none min-w-0 flex-1">
        <Sea />
      </div>
    </>
  )
}

function Heading({ step, className }: { step: OnboardingStep; className?: string }) {
  return (
    <div className={cn('flex flex-col gap-1', className)}>
      <h1 className="text-title font-medium text-balance text-foreground">{stepTitle[step]}</h1>
      <p className="text-sm text-muted-foreground">{stepLead[step]}</p>
    </div>
  )
}

function StepDots({ step }: { step: OnboardingStep }) {
  const index = onboardingSteps.indexOf(step)
  return (
    <div
      role="img"
      aria-label={`Step ${index + 1} of ${onboardingSteps.length}`}
      className="flex justify-center gap-1.5"
    >
      {onboardingSteps.map((candidate) => (
        <span
          key={candidate}
          className={cn('size-1.5 rounded-full', candidate === step ? 'bg-foreground' : 'bg-muted-foreground/40')}
        />
      ))}
    </div>
  )
}

/** One card, one line for each agent; only what needs the user takes more room. */
function Agents({ agents, removed }: { agents: OnboardingAgentView[]; removed: OnboardingRemovedAgentView[] }) {
  return (
    <div className="flex flex-col gap-3">
      <ul className="surface-card flex flex-col py-1">
        {agents.map((agent) => (
          <AgentLine key={agent.id} agent={agent} />
        ))}
      </ul>
      <div className="flex flex-wrap items-center gap-1">
        <Button variant="ghost" size="xs">
          <ArrowRotateCwIcon />
          Check again
        </Button>
        {removed.map((agent) => (
          <Button key={agent.id} variant="ghost" size="xs" aria-label={`Add ${agent.provider.name}`}>
            <PlusIcon />
            {agent.provider.name}
          </Button>
        ))}
      </div>
    </div>
  )
}

function AgentLine({ agent }: { agent: OnboardingAgentView }) {
  const { name } = agent.provider
  const signingIn = agent.signIn?.running
  const ready = agent.status === 'ready'
  return (
    <li className="flex flex-col gap-2 px-4 py-2">
      <div className="flex min-h-control-md items-center gap-3">
        <ProviderMark provider={agent.provider} className="text-foreground" />
        <span className="min-w-0 flex-1 truncate text-row text-foreground">{name}</span>
        <span className="flex shrink-0 items-center gap-1.5 text-xs text-muted-foreground">
          {signingIn || agent.status === 'checking' ? (
            <PendingIcon className="size-3.5" />
          ) : ready ? (
            <CheckCircleIcon className="size-3.5 text-status-success" />
          ) : agent.status === 'missing' ? (
            <CircleDashedIcon className="size-3.5" />
          ) : (
            <ExclamationMarkCircleIcon className="size-3.5 text-status-warning" />
          )}
          {signingIn ? 'Finish in your browser' : agentStatusLabel[agent.status]}
        </span>
        {signingIn ? (
          <Button variant="outline" size="xs">
            Cancel
          </Button>
        ) : agent.status === 'signed-out' ? (
          <Button variant="outline" size="xs">
            Sign in
          </Button>
        ) : agent.installGuide ? (
          <Button asChild variant="outline" size="xs">
            <a href={agent.installGuide} aria-label={`Install guide for ${name}`} target="_blank" rel="noreferrer">
              Install
              <ExternalLinkIcon />
            </a>
          </Button>
        ) : null}
        {signingIn ? null : (
          <IconButton
            size="xs"
            label={`Remove ${name}`}
            tooltip="Remove from your list"
            className="text-muted-foreground"
          >
            <XIcon />
          </IconButton>
        )}
      </div>
      {signingIn && agent.signIn?.url ? (
        <div className="pl-6 text-xs">
          <SignInPageLink url={agent.signIn.url} />
        </div>
      ) : null}
      {agent.command ? <CommandToCopy command={agent.command} label={`Copy the ${name} command`} /> : null}
    </li>
  )
}

function BasicRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex min-h-12 items-center gap-4 px-4 py-2">
      <span className="flex-1 text-row text-foreground">{label}</span>
      {children}
    </div>
  )
}

function Basics() {
  const [value, setValue] = useState(defaultBasics)
  return (
    <div className="surface-card flex flex-col py-1">
      <BasicRow label="Theme">
        <SettingsChoice
          label="Theme"
          value={value.theme}
          choices={[
            { value: 'system', label: 'System' },
            { value: 'light', label: 'Light' },
            { value: 'dark', label: 'Dark' }
          ]}
          onValueChange={(theme) => setValue({ ...value, theme })}
        />
      </BasicRow>
      <BasicRow label="Color theme">
        <SettingsChoice
          label="Color theme"
          value={value.palette}
          choices={[
            { value: 'neutral', label: 'Neutral' },
            { value: 'warm', label: 'Warm' },
            { value: 'cool', label: 'Cool' }
          ]}
          onValueChange={(palette) => setValue({ ...value, palette })}
        />
      </BasicRow>
      <BasicRow label="Open files in">
        <SettingsChoice
          label="Preferred editor"
          value={value.editor}
          choices={[
            { value: 'system', label: 'Default app' },
            { value: 'vscode', label: 'VS Code' },
            { value: 'cursor', label: 'Cursor' }
          ]}
          onValueChange={(editor) => setValue({ ...value, editor })}
        />
      </BasicRow>
    </div>
  )
}

const state = (
  layout: Layout,
  step: OnboardingStep,
  agents?: OnboardingAgentView[],
  removed?: OnboardingRemovedAgentView[]
) =>
  defineFixture({
    width: 1100,
    render: () => <FirstRunDirection layout={layout} step={step} agents={agents} removed={removed} />
  })

export const centeredWelcome = state('centered', 'welcome')
export const centeredAgents = state('centered', 'agents', agentsSigningIn, removedAgents)
export const centeredAgentsNoneReady = state('centered', 'agents', agentsNone)
export const centeredBasics = state('centered', 'basics')
export const splitWelcome = state('split', 'welcome')
export const splitAgents = state('split', 'agents', agentsSigningIn, removedAgents)
export const splitAgentsNoneReady = state('split', 'agents', agentsNone)
export const splitBasics = state('split', 'basics')
