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
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { WindowControlsInset } from '@/components/app-shell/window-controls-inset'
import { HammerheadArt } from '@/components/brand/hammerhead-art'
import { SceneBackdrop } from '@/components/brand/scene-backdrop'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { CommandToCopy, RowError, SignInPageLink } from '@/components/settings/provider-parts'
import { SettingsChoice } from '@/components/settings/settings-rows'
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
 * The steps keep to the left; New session's ocean stays open beside them through all three (GEN-355).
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
  const main = useRef<HTMLElement>(null)
  const stepped = useRef(false)
  // A finishing error belongs to the step that tried; another step starts without it.
  const move = (to: OnboardingStep) => {
    setFinishError(undefined)
    stepped.current = true
    setStep(to)
  }
  const back = () => move(onboardingSteps[index - 1] ?? 'welcome')
  const next = () => move(onboardingSteps[index + 1] ?? 'basics')
  // The button that changed the step leaves with it, so focus goes to the new step's heading.
  useEffect(() => {
    if (stepped.current) main.current?.querySelector('h1')?.focus()
  }, [step])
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
        <main ref={main} className="surface-panel flex min-w-0 flex-1 overflow-hidden text-foreground">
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
          <div aria-hidden="true" className="pointer-events-none min-w-0 flex-1">
            <SceneBackdrop moving fallback={<StillSea />} />
          </div>
        </main>
      </div>
    </div>
  )
}

/** What stands beside the steps where the ocean cannot be drawn: the glow, and the hammerhead where it fits whole. */
export function StillSea() {
  return (
    <div className="@container relative flex size-full items-center justify-center overflow-hidden">
      {/* The glow fades out what it holds, so the hammerhead stands beside it. */}
      <div className="new-session-glow absolute inset-0" />
      <HammerheadArt size="hero" className="relative hidden @sm:block" />
    </div>
  )
}

function WelcomeStep({ onStart }: { onStart: () => void }) {
  return (
    <StepPage step="welcome" title="Welcome to ByteBite Code" description="Direct your coding agents from one window.">
      <Button size="lg" className="w-fit" onClick={onStart}>
        Get started
        <ArrowRightIcon />
      </Button>
    </StepPage>
  )
}

/** Finishing could not be saved: the reason, in a row error's words and mark (GEN-245). */
function FinishError({ error }: { error: string }) {
  return (
    <p role="alert" className="flex items-start gap-1.5 text-xs text-foreground">
      <ExclamationMarkCircleIcon className="mt-px size-3.5 shrink-0 text-destructive" />
      Could not save that setup is finished. {error}
    </p>
  )
}

const stepName: Record<OnboardingStep, string> = { welcome: 'Welcome', agents: 'Agents', basics: 'Basics' }

/**
 * One step: where the first run stands, the step's heading and content, and the way back and on.
 * Only the content scrolls, so the way on stays in reach in a small window.
 */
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
  actions?: ReactNode
  /** Why the last way on failed, above the way back and on. */
  notice?: ReactNode
}) {
  return (
    <div className="flex w-full max-w-lg min-w-0 shrink-0 flex-col gap-4 py-8">
      <ol aria-label="Setup steps" className="flex gap-4 px-8 text-xs">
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
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-8">
        <div className="my-auto flex flex-col gap-6 py-2">
          <div className="flex flex-col gap-1">
            <h1
              tabIndex={-1}
              // ui-check-ignore bare-outline-none: only a step change focuses the heading, to announce the step
              className="text-title font-medium text-balance text-foreground outline-none"
            >
              {title}
            </h1>
            <p className="text-sm text-muted-foreground">{description}</p>
          </div>
          {children}
        </div>
      </div>
      {notice ? <div className="px-8">{notice}</div> : null}
      {actions ? <footer className="flex items-center justify-between gap-2 px-8">{actions}</footer> : null}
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
  const missing = agents.filter((agent) => agent.status === 'missing')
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
      description="One ready agent is enough to start. Removing one uninstalls nothing."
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
          <ul className="surface-card flex flex-col py-1">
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
          <p className="surface-card px-4 py-3 text-xs text-muted-foreground">
            No agents in your list. Add one below, or continue and add it later.
          </p>
        )}
        {missing.length ? (
          <p className="text-xs text-muted-foreground">
            {missing.some((agent) => agent.command)
              ? 'Install from the guide, or run the command in a terminal. '
              : 'Install from the guide. '}
            Agents are checked again when you come back.
          </p>
        ) : null}
        <div className="flex flex-wrap items-center gap-1">
          <Button variant="ghost" size="xs" onClick={onCheckAgain} disabled={checking || !agents.length}>
            {checking ? <PendingIcon /> : <ArrowRotateCwIcon />}
            Check again
          </Button>
          {removed.length ? (
            <section aria-label="Removed agents" className="flex flex-wrap gap-1">
              {removed.map((agent) => (
                <Button
                  key={agent.id}
                  variant="ghost"
                  size="xs"
                  aria-label={`Add ${agent.provider.name}`}
                  title={agent.maker}
                  disabled={busy === agent.id}
                  onClick={() => void move(agent.id, actions.onAdd, `${agent.provider.name} added to your list`)}
                >
                  <PlusIcon />
                  {agent.provider.name}
                </Button>
              ))}
            </section>
          ) : null}
        </div>
        {removed.map((agent) => (refusals[agent.id] ? <RowError key={agent.id}>{refusals[agent.id]}</RowError> : null))}
      </section>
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
  const offerSignIn = agent.status === 'signed-out' && (agent.provider.mark === 'codex' || agent.provider.mark === 'claude')
  const modelsListed = agent.provider.mark === 'opencode' && agent.status === 'ready'
  const Icon = signIn?.running ? null : status.icon
  const error = refusal ?? (signIn && !signIn.running ? (signIn.error ?? `${name} sign-in did not finish.`) : undefined)
  // Only what the status and its action leave unsaid: why it cannot start, or what still limits it.
  const detail = modelsListed
    ? openCodeCatalog.detail
    : !signIn?.running && !offerSignIn && ['unsupported', 'incompatible', 'failed', 'signed-out'].includes(agent.status)
      ? agent.reason
      : undefined
  return (
    <li className="flex flex-col gap-2 px-4 py-2">
      <div className="flex min-h-control-md items-center gap-3">
        <ProviderMark provider={agent.provider} className="text-foreground" />
        <span className="min-w-0 flex-1 truncate text-row text-foreground">{name}</span>
        <span
          role="status"
          aria-atomic="true"
          className="flex shrink-0 items-center gap-1.5 text-xs text-muted-foreground"
        >
          {Icon ? <Icon className={cn('size-3.5', status.className)} /> : <PendingIcon className="size-3.5" />}
          <span className="sr-only">{name}: </span>
          {signIn?.running
            ? 'Finish in your browser'
            : modelsListed
              ? openCodeCatalog.label
              : agentStatusLabel[agent.status]}
        </span>
        {signIn?.running ? (
          <Button variant="outline" size="xs" aria-label={`Cancel ${name} sign-in`} onClick={onCancelSignIn}>
            Cancel
          </Button>
        ) : offerSignIn || agent.signInRejected ? (
          <Button variant="outline" size="xs" disabled={busy} onClick={onSignIn}>
            {error ? 'Try again' : 'Sign in'}
          </Button>
        ) : agent.installGuide ? (
          <Button asChild variant="outline" size="xs">
            <a href={agent.installGuide} aria-label={`Install guide for ${name}`} target="_blank" rel="noreferrer">
              Install
              <ExternalLinkIcon />
            </a>
          </Button>
        ) : null}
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
      {detail ? <p className="text-xs text-muted-foreground">{detail}</p> : null}
      {signIn?.running && signIn.url ? (
        <div className="text-xs">
          <SignInPageLink url={signIn.url} />
        </div>
      ) : null}
      {agent.command ? <CommandToCopy command={agent.command} label={`Copy the ${name} command`} /> : null}
      {error ? <RowError>{error}</RowError> : null}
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
      description="You can change all of this later in Settings."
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
      <div className="surface-card flex flex-col py-1">
        <BasicRow label="Theme">
          <SettingsChoice
            label="Theme"
            value={value.theme}
            choices={themeChoices}
            onValueChange={(theme) => onValueChange({ ...value, theme })}
          />
        </BasicRow>
        <BasicRow label="Color theme">
          <SettingsChoice
            label="Color theme"
            value={value.palette}
            choices={paletteChoices}
            onValueChange={(palette) => onValueChange({ ...value, palette })}
          />
        </BasicRow>
        <BasicRow label="Preferred editor">
          <SettingsChoice
            label="Preferred editor"
            value={value.editor}
            choices={editorChoices}
            onValueChange={(editor) => onValueChange({ ...value, editor })}
          />
        </BasicRow>
      </div>
    </StepPage>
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
