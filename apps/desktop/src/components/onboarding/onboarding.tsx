import {
  ArrowRightIcon,
  ArrowRotateCwIcon,
  CheckCircleIcon,
  CircleDashedIcon,
  ExclamationMarkCircleIcon,
  XCircleIcon
} from '@/components/ui/icons'
import { useState, type ReactNode } from 'react'
import { WindowControlsInset } from '@/components/app-shell/window-controls-inset'
import { HammerheadArt } from '@/components/brand/hammerhead-art'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { CopyButton } from '@/components/session-timeline/copy-button'
import { SettingsChoice, SettingsGroup, SettingsRow } from '@/components/settings/settings-rows'
import type { PaletteSetting, ThemeSetting } from '@/components/settings/settings-sections'
import type { ChoiceView } from '@/components/settings/settings-view'
import { Button } from '@/components/ui/button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { cn } from '@/lib/class-names'
import { openCodeCatalog } from './onboarding-wording'
import { agentCanStart, onboardingSteps, type OnboardingAgentView, type OnboardingStep } from './onboarding-view'

export type EditorSetting = 'system' | 'vscode' | 'cursor'
export type OnboardingBasicsValue = { theme: ThemeSetting; palette: PaletteSetting; editor: EditorSetting }

type OnboardingProps = {
  /** The step it opens on; the first run then moves through its steps itself. */
  initialStep?: OnboardingStep
  agents: OnboardingAgentView[]
  basics: OnboardingBasicsValue
  onCheckAgain: () => void
  onBasicsChange: (value: OnboardingBasicsValue) => void
  /**
   * Leaves the first run for the app, on its New session canvas or in Settings → Providers. Resolves
   * to the reason when finishing could not be saved; the first run stays and says so.
   */
  onFinish: (then?: 'provider-settings') => Promise<string | undefined> | void
}

/**
 * The first run, before the app opens: a welcome, the agents on this Mac and a few basics, on the
 * same chrome and inset panel as the app so the move into it changes the content, not the window.
 * Settings keeps every choice made here.
 */
export function Onboarding({
  initialStep = 'welcome',
  agents,
  basics,
  onCheckAgain,
  onBasicsChange,
  onFinish
}: OnboardingProps) {
  const [step, setStep] = useState(initialStep)
  const [finishing, setFinishing] = useState(false)
  const [finishError, setFinishError] = useState<string>()
  const index = onboardingSteps.indexOf(step)
  // A finishing error belongs to the step that tried; another step starts without it.
  const back = () => {
    setFinishError(undefined)
    setStep(onboardingSteps[index - 1] ?? 'welcome')
  }
  const next = () => {
    setFinishError(undefined)
    setStep(onboardingSteps[index + 1] ?? 'basics')
  }
  const finish = async (then?: 'provider-settings') => {
    if (finishing) return
    setFinishing(true)
    setFinishError(undefined)
    const error = await onFinish(then)
    setFinishing(false)
    if (error) setFinishError(error)
  }
  const notice = finishError ? <FinishError error={finishError} /> : undefined
  return (
    <div data-slot="onboarding" className="flex h-full min-h-0 flex-col bg-sidebar text-sidebar-foreground">
      <header data-tauri-drag-region className="flex h-bar shrink-0 items-center px-2">
        <WindowControlsInset />
      </header>
      <div className="flex min-h-0 flex-1 px-2 pb-2">
        <main className="surface-panel relative isolate flex min-w-0 flex-1 flex-col overflow-y-auto text-foreground">
          <div aria-hidden="true" className="new-session-glow pointer-events-none absolute inset-0 -z-10" />
          {step === 'welcome' ? (
            <WelcomeStep onStart={next} />
          ) : step === 'agents' ? (
            <AgentsStep
              agents={agents}
              notice={notice}
              onCheckAgain={onCheckAgain}
              onBack={back}
              onContinue={next}
              finishing={finishing}
              onOpenSettings={() => void finish('provider-settings')}
            />
          ) : (
            <BasicsStep
              value={basics}
              notice={notice}
              finishing={finishing}
              onValueChange={onBasicsChange}
              onBack={back}
              onFinish={() => void finish()}
            />
          )}
        </main>
      </div>
    </div>
  )
}

function WelcomeStep({ onStart }: { onStart: () => void }) {
  return (
    <div className="mx-auto flex w-full max-w-xl flex-1 flex-col items-center justify-center gap-8 px-6 py-12 text-center">
      <HammerheadArt size="hero" className="-mb-2 max-w-full overflow-hidden" />
      <div className="flex flex-col items-center gap-2">
        <p className="text-sm text-muted-foreground">Welcome to</p>
        <h1 className="text-title font-medium text-foreground">ByteBite Code</h1>
        <p className="max-w-md text-sm text-muted-foreground">Direct your coding agents from one window.</p>
      </div>
      <div className="flex flex-col items-center gap-4">
        <Button size="lg" onClick={onStart}>
          Get started
          <ArrowRightIcon />
        </Button>
        <StepDots step="welcome" />
      </div>
    </div>
  )
}

/** Finishing could not be saved: the reason, in a row error's words and mark (GEN-245). */
function FinishError({ error }: { error: string }) {
  return (
    <p role="alert" className="flex items-start gap-1.5 px-4 text-xs text-foreground">
      <ExclamationMarkCircleIcon className="mt-px size-3.5 shrink-0 text-destructive" />
      Could not save that setup is finished. {error}
    </p>
  )
}

/** The page of a step after the welcome: its heading, its content and the way back and on. */
function StepPage({
  step,
  title,
  description,
  children,
  actions,
  notice
}: {
  step: OnboardingStep
  title: string
  description: string
  children: ReactNode
  actions: ReactNode
  /** Why the last way on failed, above the way back and on. */
  notice?: ReactNode
}) {
  return (
    <div className="mx-auto flex w-full max-w-xl flex-1 flex-col justify-center gap-6 px-6 py-12">
      <div className="flex flex-col gap-1 px-4">
        <h1 className="text-title font-medium text-foreground">{title}</h1>
        <p className="text-sm text-muted-foreground">{description}</p>
      </div>
      <div className="flex flex-col gap-6">{children}</div>
      {notice}
      <footer className="flex items-center gap-2 px-4 pt-2">
        <StepDots step={step} />
        <div className="flex-1" />
        {actions}
      </footer>
    </div>
  )
}

function AgentsStep({
  agents,
  notice,
  onCheckAgain,
  onBack,
  onContinue,
  finishing,
  onOpenSettings
}: {
  agents: OnboardingAgentView[]
  notice?: ReactNode
  onCheckAgain: () => void
  onBack: () => void
  onContinue: () => void
  finishing?: boolean
  /** Finishes the first run into Settings → Providers, where an account signs in from the app. */
  onOpenSettings?: () => void
}) {
  const checking = agents.some((agent) => agent.status === 'checking')
  const ready = agents.some(agentCanStart)
  return (
    <StepPage
      step="agents"
      notice={notice}
      title="Set up your agents"
      description="You only need one coding agent on this computer. Checking your setup won’t send a message to a model."
      actions={
        <>
          <Button variant="ghost" onClick={onBack}>
            Back
          </Button>
          {ready || checking ? (
            <Button onClick={onContinue} disabled={!ready}>
              Continue
            </Button>
          ) : (
            <Button variant="secondary" onClick={onContinue}>
              Continue without an agent
            </Button>
          )}
        </>
      }
    >
      <section aria-label="Agents" className="flex flex-col gap-3">
        <ul className="surface-inset flex flex-col py-1">
          {agents.map((agent) => (
            <AgentRow
              key={agent.id}
              agent={agent}
              finishing={finishing}
              onOpenSettings={agent.status === 'signed-out' ? onOpenSettings : undefined}
            />
          ))}
        </ul>
        <div className="flex items-center gap-3 px-4">
          <Button variant="outline" size="sm" onClick={onCheckAgain} disabled={checking}>
            {checking ? <PendingIcon /> : <ArrowRotateCwIcon />}
            Check again
          </Button>
          <p className="text-xs text-muted-foreground">
            {ready
              ? 'You can add more accounts in Settings → Providers.'
              : 'You can finish setup later in Settings → Providers.'}
          </p>
        </div>
      </section>
    </StepPage>
  )
}

const agentStatus = {
  checking: { label: 'Checking…', icon: null, className: 'text-muted-foreground' },
  ready: { label: 'Ready', icon: CheckCircleIcon, className: 'text-status-success' },
  unsupported: { label: 'Unsupported version', icon: ExclamationMarkCircleIcon, className: 'text-status-warning' },
  missing: { label: 'Not installed', icon: CircleDashedIcon, className: 'text-muted-foreground' },
  'signed-out': { label: 'Not signed in', icon: ExclamationMarkCircleIcon, className: 'text-status-warning' },
  incompatible: { label: 'Needs an update', icon: XCircleIcon, className: 'text-destructive' },
  failed: { label: 'Check failed', icon: XCircleIcon, className: 'text-destructive' }
} as const

function AgentRow({
  agent,
  finishing,
  onOpenSettings
}: {
  agent: OnboardingAgentView
  /** Open Settings is saving the finished first run; the button stays, busy. */
  finishing?: boolean
  onOpenSettings?: () => void
}) {
  const status = agentStatus[agent.status]
  const modelsListed = agent.provider.mark === 'opencode' && agent.status === 'ready'
  const Icon = status.icon
  const detail =
    agent.status === 'checking'
      ? 'Looking for it on this computer'
      : (agent.reason ?? (agent.version ? `Version ${agent.version}` : undefined))
  return (
    // The command sits in the text column, so it lines up with the name above it.
    <li className="flex items-start gap-3 px-4 py-3">
      <ProviderMark provider={agent.provider} className="pt-0.5 text-foreground" />
      <div className="flex min-w-0 flex-1 flex-col gap-2">
        <div className="flex items-start gap-3">
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            <span className="text-row text-foreground">{agent.provider.name}</span>
            {detail ? <span className="text-xs text-muted-foreground">{detail}</span> : null}
            {modelsListed ? <span className="text-xs text-muted-foreground">{openCodeCatalog.detail}</span> : null}
          </div>
          <span className={cn('flex shrink-0 items-center gap-1.5 text-xs', status.className)}>
            {Icon ? <Icon className="size-3.5" /> : <PendingIcon className="size-3.5" />}
            {modelsListed ? openCodeCatalog.label : status.label}
          </span>
        </div>
        {agent.command ? (
          <div className="flex items-center gap-2 rounded-md bg-muted py-1 pr-1 pl-3">
            <code className="min-w-0 flex-1 truncate font-mono text-xs text-foreground">{agent.command}</code>
            <CopyButton text={agent.command} label={`Copy the ${agent.provider.name} command`} />
          </div>
        ) : null}
        {onOpenSettings ? (
          <Button variant="outline" size="xs" className="w-fit" disabled={finishing} onClick={onOpenSettings}>
            {finishing ? <PendingIcon /> : null}
            Open Settings
          </Button>
        ) : null}
      </div>
    </li>
  )
}

const themeChoices: ChoiceView<ThemeSetting>[] = [
  { value: 'system', label: 'System' },
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' }
]
const paletteChoices: ChoiceView<PaletteSetting>[] = [
  { value: 'neutral', label: 'Neutral' },
  { value: 'warm', label: 'Warm' },
  { value: 'cool', label: 'Cool' }
]

const editorChoices: ChoiceView<EditorSetting>[] = [
  { value: 'system', label: 'Default app' },
  { value: 'vscode', label: 'VS Code' },
  { value: 'cursor', label: 'Cursor' }
]

function BasicsStep({
  value,
  notice,
  finishing,
  onValueChange,
  onBack,
  onFinish
}: {
  value: OnboardingBasicsValue
  notice?: ReactNode
  finishing: boolean
  onValueChange: (value: OnboardingBasicsValue) => void
  onBack: () => void
  onFinish: () => void
}) {
  return (
    <StepPage
      step="basics"
      notice={notice}
      title="Make it yours"
      description="A few basics to start with. Everything here stays in Settings."
      actions={
        <>
          <Button variant="ghost" onClick={onBack}>
            Back
          </Button>
          <Button onClick={onFinish} disabled={finishing}>
            Start using ByteBite Code
            {finishing ? <PendingIcon /> : <ArrowRightIcon />}
          </Button>
        </>
      }
    >
      <SettingsGroup title="Appearance">
        <SettingsRow label="Theme">
          <SettingsChoice
            label="Theme"
            value={value.theme}
            choices={themeChoices}
            onValueChange={(theme) => onValueChange({ ...value, theme })}
          />
        </SettingsRow>
        <SettingsRow label="Color theme" description="Tints the neutral surfaces, in light and in dark.">
          <SettingsChoice
            label="Color theme"
            value={value.palette}
            choices={paletteChoices}
            onValueChange={(palette) => onValueChange({ ...value, palette })}
          />
        </SettingsRow>
      </SettingsGroup>
      <SettingsGroup title="Editor">
        <SettingsRow label="Preferred editor" description="Used when opening workspace files in an editor.">
          <SettingsChoice
            label="Preferred editor"
            value={value.editor}
            choices={editorChoices}
            onValueChange={(editor) => onValueChange({ ...value, editor })}
          />
        </SettingsRow>
      </SettingsGroup>
    </StepPage>
  )
}

/** Where the first run stands: one dot per step, the current one in the text color. */
function StepDots({ step }: { step: OnboardingStep }) {
  const index = onboardingSteps.indexOf(step)
  return (
    <div role="img" aria-label={`Step ${index + 1} of ${onboardingSteps.length}`} className="flex items-center gap-1.5">
      {onboardingSteps.map((candidate, position) => (
        <span
          key={candidate}
          className={cn(
            'size-1.5 rounded-full transition-colors',
            position === index ? 'bg-foreground' : 'bg-muted-foreground/40'
          )}
        />
      ))}
    </div>
  )
}
