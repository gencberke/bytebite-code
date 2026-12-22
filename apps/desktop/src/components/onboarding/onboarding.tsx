import {
  ArrowRightIcon,
  ArrowRotateCwIcon,
  CheckCircleIcon,
  CircleDashedIcon,
  ExclamationMarkCircleIcon,
  ExternalLinkIcon,
  PlusIcon,
  XCircleIcon,
  XIcon
} from '@/components/ui/icons'
import { useRef, useState, type ReactNode } from 'react'
import { WindowControlsInset } from '@/components/app-shell/window-controls-inset'
import { HammerheadArt } from '@/components/brand/hammerhead-art'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { CommandToCopy, RowError, SignInPageLink } from '@/components/settings/provider-parts'
import { SettingsChoice, SettingsGroup, SettingsRow } from '@/components/settings/settings-rows'
import type { PaletteSetting, ThemeSetting } from '@/components/settings/settings-sections'
import type { ChoiceView } from '@/components/settings/settings-view'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { PendingIcon } from '@/components/ui/pending-icon'
import { cn } from '@/lib/class-names'
import { agentStatusLabel, openCodeCatalog } from './onboarding-wording'
import {
  agentCanStart,
  onboardingSteps,
  type OnboardingAgentView,
  type OnboardingRemovedAgentView,
  type OnboardingStep
} from './onboarding-view'

export type EditorSetting = 'system' | 'vscode' | 'cursor'
export type OnboardingBasicsValue = { theme: ThemeSetting; palette: PaletteSetting; editor: EditorSetting }

/** What the agents step does; each resolves to the engine's refusal, if any, which stays on its row. */
export type OnboardingAgentActions = {
  onSignIn: (id: string) => Promise<string | undefined>
  onCancelSignIn: (id: string) => void
  onRemove: (id: string) => Promise<string | undefined>
  onAdd: (id: string) => Promise<string | undefined>
}

type OnboardingProps = {
  /** The step it opens on; the first run then moves through its steps itself. */
  initialStep?: OnboardingStep
  agents: OnboardingAgentView[]
  /** Agents taken off the list, offered under it. */
  removedAgents?: OnboardingRemovedAgentView[]
  agentActions: OnboardingAgentActions
  basics: OnboardingBasicsValue
  onCheckAgain: () => void
  onBasicsChange: (value: OnboardingBasicsValue) => void
  /**
   * Leaves the first run for the app, on its New session canvas. Resolves to the reason when
   * finishing could not be saved; the first run stays and says so.
   */
  onFinish: () => Promise<string | undefined> | void
}

/**
 * The first run, before the app opens: a welcome, the agents on this Mac and a few basics, on the
 * same chrome and inset panel as the app so the move into it changes the content, not the window.
 * Settings keeps every choice made here.
 */
export function Onboarding({
  initialStep = 'welcome',
  agents,
  removedAgents = [],
  agentActions,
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
  const finish = async () => {
    if (finishing) return
    setFinishing(true)
    setFinishError(undefined)
    const error = await onFinish()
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
              removed={removedAgents}
              actions={agentActions}
              onCheckAgain={onCheckAgain}
              onBack={back}
              onContinue={next}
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
  removed,
  actions,
  onCheckAgain,
  onBack,
  onContinue
}: {
  agents: OnboardingAgentView[]
  removed: OnboardingRemovedAgentView[]
  actions: OnboardingAgentActions
  onCheckAgain: () => void
  onBack: () => void
  onContinue: () => void
}) {
  const checking = agents.some((agent) => agent.status === 'checking')
  const ready = agents.some(agentCanStart)
  // A refused action explains itself on its own agent until the next try.
  const [refusals, setRefusals] = useState<Record<string, string | undefined>>({})
  const [busy, setBusy] = useState<string>()
  // What the last removal or addition did, for a screen reader.
  const [moved, setMoved] = useState('')
  const list = useRef<HTMLElement>(null)
  /** Removing or adding takes its own button away, so focus stays with the list it changed. */
  const move = async (id: string, action: (id: string) => Promise<string | undefined>, done: string) => {
    if (!(await run(id, action))) return
    setMoved(done)
    list.current?.focus()
  }
  const run = async (id: string, action: (id: string) => Promise<string | undefined>) => {
    setBusy(id)
    setRefusals((current) => ({ ...current, [id]: undefined }))
    try {
      const refusal = await action(id)
      setRefusals((current) => ({ ...current, [id]: refusal }))
      return !refusal
    } catch (failure) {
      setRefusals((current) => ({ ...current, [id]: String(failure) }))
      return false
    } finally {
      setBusy(undefined)
    }
  }
  return (
    <StepPage
      step="agents"
      title="Set up your agents"
      description="One ready agent is enough to start. Remove the ones you do not use: nothing is uninstalled, and you can add them back."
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
      <p role="status" className="sr-only">
        {moved}
      </p>
      <section ref={list} aria-label="Agents" tabIndex={-1} className="focus-ring flex flex-col gap-3 rounded-lg">
        {agents.length ? (
          <ul className="surface-inset flex flex-col py-1">
            {agents.map((agent) => (
              <AgentRow
                key={agent.id}
                agent={agent}
                busy={busy === agent.id}
                refusal={refusals[agent.id]}
                onSignIn={() => void run(agent.id, actions.onSignIn)}
                onCancelSignIn={() => actions.onCancelSignIn(agent.id)}
                onRemove={() => void move(agent.id, actions.onRemove, `${agent.provider.name} removed from your list`)}
              />
            ))}
          </ul>
        ) : (
          <p className="surface-inset px-4 py-3 text-xs text-muted-foreground">
            No agents in your list. Add one below, or continue and add it later.
          </p>
        )}
        <div className="flex items-center gap-3 px-4">
          <Button variant="outline" size="sm" onClick={onCheckAgain} disabled={checking || !agents.length}>
            {checking ? <PendingIcon /> : <ArrowRotateCwIcon />}
            Check again
          </Button>
          <p className="text-xs text-muted-foreground">Checking never sends a message to a model. You can change this later in Settings → Providers.</p>
        </div>
      </section>
      {removed.length ? (
        <section aria-label="Removed agents" className="flex flex-col gap-2">
          <h2 className="px-4 text-row font-medium text-foreground">Not in your list</h2>
          <ul className="surface-inset flex flex-col py-1">
            {removed.map((agent) => (
              <li key={agent.id} className="flex flex-col gap-2 px-4 py-2">
                <div className="flex items-center gap-3">
                  <ProviderMark provider={agent.provider} className="text-muted-foreground" />
                  <div className="flex min-w-0 flex-1 flex-col">
                    <span className="text-row text-foreground">{agent.provider.name}</span>
                    <span className="text-xs text-muted-foreground">{agent.maker}</span>
                  </div>
                  <Button
                    variant="outline"
                    size="xs"
                    aria-label={`Add ${agent.provider.name}`}
                    disabled={busy === agent.id}
                    onClick={() => void move(agent.id, actions.onAdd, `${agent.provider.name} added to your list`)}
                  >
                    <PlusIcon />
                    Add
                  </Button>
                </div>
                {refusals[agent.id] ? <RowError>{refusals[agent.id]}</RowError> : null}
              </li>
            ))}
          </ul>
        </section>
      ) : null}
    </StepPage>
  )
}

const agentStatusMark = {
  checking: { icon: null, className: 'text-muted-foreground' },
  ready: { icon: CheckCircleIcon, className: 'text-status-success' },
  unsupported: { icon: ExclamationMarkCircleIcon, className: 'text-status-warning-text' },
  missing: { icon: CircleDashedIcon, className: 'text-muted-foreground' },
  'signed-out': { icon: ExclamationMarkCircleIcon, className: 'text-status-warning-text' },
  incompatible: { icon: XCircleIcon, className: 'text-destructive' },
  failed: { icon: XCircleIcon, className: 'text-destructive' }
} as const

/** One agent, its state and the one thing it needs next, which happens here (GEN-352). */
function AgentRow({
  agent,
  busy,
  refusal,
  onSignIn,
  onCancelSignIn,
  onRemove
}: {
  agent: OnboardingAgentView
  busy: boolean
  refusal?: string
  onSignIn: () => void
  onCancelSignIn: () => void
  onRemove: () => void
}) {
  const { signIn } = agent
  const { name } = agent.provider
  const status = agentStatusMark[agent.status]
  const modelsListed = agent.provider.mark === 'opencode' && agent.status === 'ready'
  const Icon = signIn?.running ? null : status.icon
  const error = refusal ?? (signIn && !signIn.running ? (signIn.error ?? `${name} sign-in did not finish.`) : undefined)
  const detail = signIn?.running
    ? 'Finish in your browser.'
    : agent.status === 'checking'
      ? 'Looking for it on this computer'
      : agent.status === 'signed-out'
        ? 'Installed. Sign in with your own account to use it.'
        : agent.status === 'missing'
          ? 'Install it to use it here. It is checked again when you come back to this window.'
          : (agent.reason ?? (agent.version ? `Version ${agent.version}` : undefined))
  return (
    // The command sits in the text column, so it lines up with the name above it.
    <li className="flex items-start gap-3 px-4 py-3">
      <ProviderMark provider={agent.provider} className="pt-0.5 text-foreground" />
      <div className="flex min-w-0 flex-1 flex-col gap-2">
        <div className="flex items-start gap-3">
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            <span className="text-row text-foreground">{name}</span>
            {detail ? <span className="text-xs text-muted-foreground">{detail}</span> : null}
            {modelsListed ? <span className="text-xs text-muted-foreground">{openCodeCatalog.detail}</span> : null}
          </div>
          <span
            role="status"
            aria-atomic="true"
            className={cn(
              'flex min-h-control-xs shrink-0 items-center gap-1.5 text-xs',
              signIn?.running ? 'text-muted-foreground' : status.className
            )}
          >
            {Icon ? <Icon className="size-3.5" /> : <PendingIcon className="size-3.5" />}
            <span className="sr-only">{name}: </span>
            {signIn?.running ? 'Signing in…' : modelsListed ? openCodeCatalog.label : agentStatusLabel[agent.status]}
          </span>
          {signIn?.running ? null : (
          <IconButton
            size="xs"
            label={`Remove ${name}`}
            tooltip="Remove from your list"
            className="text-muted-foreground"
            disabled={busy}
            onClick={onRemove}
          >
            <XIcon />
          </IconButton>
          )}
        </div>
        {agent.command ? <CommandToCopy command={agent.command} label={`Copy the ${name} command`} /> : null}
        {error ? <RowError>{error}</RowError> : null}
        {signIn?.running ? (
          <span className="flex flex-wrap items-center gap-3 text-xs">
            <SignInPageLink url={signIn.url} />
            <Button variant="outline" size="xs" onClick={onCancelSignIn}>
              Cancel sign-in
            </Button>
          </span>
        ) : agent.status === 'signed-out' || agent.signInRejected ? (
          <Button variant="outline" size="xs" className="w-fit" disabled={busy} onClick={onSignIn}>
            {error ? 'Try again' : 'Sign in'}
          </Button>
        ) : agent.installGuide ? (
          <Button asChild variant="outline" size="xs" className="w-fit">
            <a href={agent.installGuide} aria-label={`Install guide for ${name}`} target="_blank" rel="noreferrer">
              Install guide
              <ExternalLinkIcon />
            </a>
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
