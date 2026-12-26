import { useEffect, useRef, useState } from 'react'
import { agentName, installCommands, openCodeCatalog } from '@/components/onboarding/onboarding-wording'
import type { ProviderView } from '@/components/session-list/session-list-view'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { Field } from '@/components/ui/field'
import {
  CheckCircleIcon,
  CircleDashedIcon,
  ExclamationMarkCircleIcon,
  ExternalLinkIcon,
  PlusIcon,
  WarningIcon
} from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { PendingIcon } from '@/components/ui/pending-icon'
import { RowButton } from '@/components/ui/row-button'
import type {
  ProviderEntryInput,
  ProviderEntryView,
  ProviderSaveResult,
  RemovedProviderView
} from './provider-management-view'
import { installGuides, providerMakers } from './provider-management-wording'
import { CommandToCopy, ProviderTile, RowError, SignInPageLink, UpdateCommand, UpdateStatus } from './provider-parts'

type Provider = ProviderEntryInput['provider']
type AccountProvider = 'Codex' | 'Claude'

/** Where Add provider stands: the choice, a second account's name, then what is left until it is ready. */
export type AddProviderStep =
  | { kind: 'choose' }
  | { kind: 'account'; provider: AccountProvider }
  | { kind: 'setup'; find: (instance: ProviderEntryView) => boolean; email?: string; startSignIn?: boolean }

const providerOrder: Provider[] = ['Codex', 'Claude', 'Antigravity', 'OpenCode']

/** Codex and Claude Code can run several accounts side by side; the others run as their one CLI. */
export const takesAccounts = (provider: Provider): provider is AccountProvider =>
  provider === 'Codex' || provider === 'Claude'

/**
 * Adding a provider from start to finish in one window (GEN-352): pick it, name it when it is
 * another account, then follow its command-line tool and sign-in until it is ready. Closing early
 * loses nothing; its row in Providers shows the same next step.
 */
export function AddProviderDialog({
  initialStep = { kind: 'choose' },
  instances,
  removed,
  onRestore,
  onSave,
  onSignIn,
  onCancelSignIn,
  onCheck,
  onUpdate,
  onClose
}: {
  initialStep?: AddProviderStep
  instances: ProviderEntryView[]
  removed: RemovedProviderView[]
  onRestore(id: string): Promise<string | undefined>
  onSave(value: ProviderEntryInput): Promise<ProviderSaveResult>
  onSignIn?(id: string, email?: string): Promise<string | undefined>
  onCancelSignIn?(id: string): void
  onCheck(id: string): void
  /** Runs the CLI's update when its version cannot work here. */
  onUpdate?(id: string): void
  onClose(): void
}) {
  const [step, setStep] = useState(initialStep)
  // Saving an account must finish before the window can close over its answer.
  const [busy, setBusy] = useState(false)
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) onClose()
      }}
    >
      <DialogContent>
        {step.kind === 'choose' ? (
          <ChooseProvider
            instances={instances}
            removed={removed}
            busy={busy}
            onBusy={setBusy}
            onRestore={onRestore}
            onStep={setStep}
          />
        ) : step.kind === 'account' ? (
          <AccountForm
            provider={step.provider}
            busy={busy}
            onBusy={setBusy}
            onBack={initialStep.kind === 'choose' ? () => setStep({ kind: 'choose' }) : undefined}
            onClose={onClose}
            onSave={async (value) => {
              const { error, profileId } = await onSave(value)
              if (error) return error
              if (profileId)
                setStep({
                  kind: 'setup',
                  find: (instance) => instance.profile?.id === profileId,
                  email: value.email,
                  startSignIn: true
                })
              else onClose()
              return undefined
            }}
          />
        ) : (
          <ProviderSetup
            instance={instances.find(step.find)}
            email={step.email}
            startSignIn={step.startSignIn}
            onSignIn={onSignIn}
            onCancelSignIn={onCancelSignIn}
            onCheck={onCheck}
            onUpdate={onUpdate}
            onClose={onClose}
          />
        )}
      </DialogContent>
    </Dialog>
  )
}

type Choice = { provider: Provider; mark: ProviderView; removedId?: string }

function ChooseProvider({
  instances,
  removed,
  busy,
  onBusy,
  onRestore,
  onStep
}: {
  instances: ProviderEntryView[]
  removed: RemovedProviderView[]
  busy: boolean
  onBusy(busy: boolean): void
  onRestore(id: string): Promise<string | undefined>
  onStep(step: AddProviderStep): void
}) {
  const [error, setError] = useState<string>()
  const choices = providerOrder.flatMap((provider): Choice[] => {
    const gone = removed.find((entry) => entry.provider === provider)
    if (gone) return [{ provider, mark: gone.mark, removedId: gone.id }]
    const listed = instances.find((entry) => entry.provider === provider)
    return listed ? [{ provider, mark: listed.mark }] : []
  })
  // What is missing from the list comes first; the rest can only gain another account.
  choices.sort((a, b) => Number(!a.removedId) - Number(!b.removedId))
  const choose = async ({ provider, removedId }: Choice) => {
    setError(undefined)
    if (!removedId) {
      if (takesAccounts(provider)) onStep({ kind: 'account', provider })
      return
    }
    onBusy(true)
    try {
      const refusal = await onRestore(removedId)
      if (refusal) setError(refusal)
      else onStep({ kind: 'setup', find: (instance) => instance.id === removedId })
    } catch (failure) {
      setError(String(failure))
    } finally {
      onBusy(false)
    }
  }
  return (
    <>
      <DialogHeader>
        <DialogTitle>Add a provider</DialogTitle>
        <DialogDescription>
          Choose a coding agent. It runs on this computer with your own account; the next step shows what it still
          needs.
        </DialogDescription>
      </DialogHeader>
      <ul aria-label="Providers to add" className="surface-inset flex flex-col p-1">
        {choices.map((choice) => {
          const { provider, mark, removedId } = choice
          const another = !removedId && takesAccounts(provider)
          return (
            <li key={provider}>
              <RowButton
                className="min-h-13 gap-3 px-3 py-2"
                disabled={busy || (!removedId && !another)}
                onClick={() => void choose(choice)}
              >
                <ProviderTile mark={mark} />
                <span className="flex min-w-0 flex-1 flex-col">
                  <span className="text-row text-foreground">{agentName[provider]}</span>
                  <span className="text-xs text-muted-foreground">
                    {removedId ? providerMakers[provider] : another ? 'In your list' : 'In your list, with one account'}
                  </span>
                </span>
                {removedId || another ? (
                  <span className="flex shrink-0 items-center gap-1.5 text-xs text-foreground">
                    <PlusIcon className="size-3.5" />
                    {removedId ? 'Add' : 'Another account'}
                  </span>
                ) : (
                  <CheckCircleIcon className="size-3.5 shrink-0 text-muted-foreground" />
                )}
              </RowButton>
            </li>
          )
        })}
      </ul>
      {error ? <RowError>{error}</RowError> : null}
    </>
  )
}

/** Another account needs only a name: the app finds the CLI and keeps its directory (GEN-223). */
export function AccountForm({
  provider,
  value,
  busy = false,
  initialError,
  onBusy,
  onSave,
  onBack,
  onClose
}: {
  provider: AccountProvider
  value?: Partial<ProviderEntryInput>
  busy?: boolean
  initialError?: string
  onBusy?(busy: boolean): void
  onSave(value: ProviderEntryInput): Promise<string | undefined>
  onBack?(): void
  onClose(): void
}) {
  const [input, setInput] = useState<ProviderEntryInput>({
    name: '',
    command: '',
    configDirectory: '',
    ...value,
    provider
  })
  const [error, setError] = useState(initialError)
  const name = agentName[provider]
  return (
    <form
      className="space-y-4"
      onSubmit={async (event) => {
        event.preventDefault()
        if (busy) return
        onBusy?.(true)
        try {
          setError(await onSave(input))
        } catch (failure) {
          setError(String(failure))
        } finally {
          onBusy?.(false)
        }
      }}
    >
      <DialogHeader>
        <DialogTitle>Add another {name} account</DialogTitle>
        <DialogDescription>
          Use another sign-in beside the ones you have. You sign in with the provider in your browser next.
        </DialogDescription>
      </DialogHeader>
      <Field label="Name">
        <Input
          aria-label="Account name"
          autoFocus
          placeholder="e.g. Personal or Work"
          value={input.name}
          onChange={(event) => setInput({ ...input, name: event.target.value })}
        />
      </Field>
      {provider === 'Claude' ? (
        <Field label="Email (optional)">
          <Input
            aria-label="Account email"
            type="email"
            autoComplete="email"
            placeholder="Pre-fills the Claude sign-in page"
            value={input.email ?? ''}
            onChange={(event) => setInput({ ...input, email: event.target.value })}
          />
        </Field>
      ) : null}
      <details className="group text-row">
        <summary className="focus-ring w-fit cursor-default rounded-xs text-muted-foreground">Advanced</summary>
        <div className="mt-3 space-y-4">
          <AccountPathFields input={input} directoryPlaceholder="Created by ByteBite Code" onChange={setInput} />
        </div>
      </details>
      {error ? <RowError>{error}</RowError> : null}
      <DialogFooter>
        <Button variant="ghost" disabled={busy} onClick={onBack ?? onClose}>
          {onBack ? 'Back' : 'Cancel'}
        </Button>
        <Button type="submit" disabled={busy || !input.name.trim()}>
          {busy ? 'Adding…' : 'Continue'}
        </Button>
      </DialogFooter>
    </form>
  )
}

/** The CLI and directory an account runs with; both have a working default when it is added. */
export function AccountPathFields({
  input,
  identityLocked = false,
  directoryPlaceholder,
  onChange
}: {
  input: ProviderEntryInput
  /** Saved Sessions name this directory, so it stays. */
  identityLocked?: boolean
  directoryPlaceholder: string
  onChange(input: ProviderEntryInput): void
}) {
  return (
    <>
      <Field label="Executable path">
        <Input
          aria-label="Provider executable path"
          placeholder="Found automatically"
          value={input.command}
          onChange={(event) => onChange({ ...input, command: event.target.value })}
        />
      </Field>
      <Field label="Configuration directory">
        <Input
          aria-label="Configuration directory"
          disabled={identityLocked}
          value={input.configDirectory}
          placeholder={directoryPlaceholder}
          onChange={(event) => onChange({ ...input, configDirectory: event.target.value })}
        />
      </Field>
    </>
  )
}

type LineState = 'done' | 'warning' | 'pending' | 'todo' | 'waiting'

/** One of the two things a provider needs: its command-line tool, then an account. */
function SetupLine({ state, label, detail }: { state: LineState; label: string; detail?: string }) {
  return (
    <li className="flex min-h-control-md items-center gap-2 text-row text-foreground">
      {state === 'done' ? (
        <CheckCircleIcon className="size-4 shrink-0 text-status-success" />
      ) : state === 'pending' ? (
        <PendingIcon className="size-4" />
      ) : state === 'warning' ? (
        <WarningIcon className="size-4 shrink-0 text-status-warning-text" />
      ) : state === 'todo' ? (
        <ExclamationMarkCircleIcon className="size-4 shrink-0 text-status-warning" />
      ) : (
        <CircleDashedIcon className="size-4 shrink-0 text-muted-foreground" />
      )}
      <span className="flex-1">{label}</span>
      {detail ? <span className="text-xs text-muted-foreground tabular-nums">{detail}</span> : null}
    </li>
  )
}

/** Both lines from the one check the engine makes; a failed check that read a version found the tool. */
function setupLines(instance: ProviderEntryView | undefined): { tool: LineState; account: LineState; note: string } {
  if (instance?.signIn?.running) return { tool: 'done', account: 'pending', note: 'Waiting for your browser…' }
  switch (instance?.status) {
    case 'ready':
    case 'unsupported':
      return {
        tool: instance.status === 'unsupported' ? 'warning' : 'done',
        account: 'done',
        note: instance.provider === 'OpenCode' ? openCodeCatalog.label : 'Signed in'
      }
    case 'signed-out':
      return { tool: 'done', account: 'todo', note: 'Not signed in' }
    case 'missing':
    case 'incompatible':
      return { tool: 'todo', account: 'waiting', note: 'Next' }
    case 'failed':
      return instance.version
        ? { tool: 'done', account: 'todo', note: instance.authenticationRejected ? 'Sign in again' : 'Check failed' }
        : { tool: 'todo', account: 'waiting', note: 'Next' }
    default:
      return { tool: 'pending', account: 'waiting', note: 'Next' }
  }
}

const toolDetail = (instance: ProviderEntryView | undefined) => {
  switch (instance?.status) {
    case undefined:
    case 'unchecked':
    case 'checking':
      return 'Looking for it…'
    case 'missing':
      return instance.profile?.executablePath ? 'Path not found' : 'Not installed'
    case 'incompatible':
      return 'Needs an update'
    default:
      return instance?.version ?? (instance?.status === 'failed' ? 'Check failed' : 'Installed')
  }
}

/** What one provider still needs, following its checks until it is ready. */
export function ProviderSetup({
  instance,
  email,
  startSignIn = false,
  onSignIn,
  onCancelSignIn,
  onCheck,
  onUpdate,
  onClose
}: {
  instance?: ProviderEntryView
  email?: string
  /** An account the user just named signs in at once when its first check finds it signed out (GEN-223). */
  startSignIn?: boolean
  onSignIn?(id: string, email?: string): Promise<string | undefined>
  onCancelSignIn?(id: string): void
  onCheck(id: string): void
  /** Runs the CLI's update when its version cannot work here. */
  onUpdate?(id: string): void
  onClose(): void
}) {
  const [refusal, setRefusal] = useState<string>()
  const started = useRef(false)
  const start = (id: string) => {
    if (!onSignIn) return
    setRefusal(undefined)
    void onSignIn(id, email).then(setRefusal, (failure) => setRefusal(String(failure)))
  }
  const id = instance?.id
  const signedOut = instance?.status === 'signed-out' && takesAccounts(instance.provider) && !instance.signIn
  // The provider refused the account it has, so signing in again is the way on, as on the row.
  const rejected = instance?.status === 'failed' && !!instance.authenticationRejected
  useEffect(() => {
    if (!startSignIn || !signedOut || !id || started.current) return
    started.current = true
    start(id)
    // Starts once, when the account's first check has found it signed out.
  }, [startSignIn, signedOut, id])
  const name = instance ? agentName[instance.provider] : 'the provider'
  const signIn = instance?.signIn
  const ready = !signIn && (instance?.status === 'ready' || instance?.status === 'unsupported')
  const signInFailure = ready
    ? undefined
    : (refusal ?? (signIn && !signIn.running ? (signIn.error ?? `${name} sign-in did not finish.`) : undefined))
  const checkFailure =
    instance?.status === 'failed' ||
    instance?.status === 'incompatible' ||
    (instance?.status === 'signed-out' && !takesAccounts(instance.provider))
      ? (instance.reason ?? 'The account check failed.')
      : undefined
  const update = instance?.status === 'incompatible' ? instance.update : undefined
  const updating = update?.state === 'updating'
  const updatable = !!onUpdate && !!update && !update.manualCommand && !updating
  const lines = setupLines(instance)
  const missing = instance?.status === 'missing' && !signIn?.running
  const missingPath = missing && instance.profile?.executablePath
  const command =
    missing && !missingPath && takesAccounts(instance.provider) ? installCommands[instance.provider] : undefined
  return (
    <>
      <DialogHeader>
        <DialogTitle>
          {ready
            ? `${name} ${instance?.status === 'unsupported' ? 'can be used' : 'is ready'}`
            : instance?.profile
              ? `Set up ${name} · ${instance.name}`
              : `Set up ${name}`}
        </DialogTitle>
        <DialogDescription>
          {ready
            ? 'Choose it from the model menu when you start a session.'
            : 'It needs its command-line tool on this computer and an account signed in.'}
        </DialogDescription>
      </DialogHeader>
      <div className="flex flex-col gap-3" aria-live="polite" data-slot="provider-setup-steps">
        <ol className="surface-inset flex flex-col px-3 py-1">
          <SetupLine state={lines.tool} label="Command-line tool" detail={toolDetail(instance)} />
          <SetupLine state={lines.account} label="Account" detail={lines.note} />
        </ol>
        {ready ? (
          instance?.status === 'unsupported' && instance.reason ? (
            <p className="text-xs text-muted-foreground">{instance.reason}</p>
          ) : instance?.provider === 'OpenCode' ? (
            <p className="text-xs text-muted-foreground">{openCodeCatalog.detail}</p>
          ) : null
        ) : signIn?.running ? (
          <div className="flex flex-col gap-1.5 text-row text-foreground">
            <p>
              Finish signing in to {name} in your browser{email?.trim() ? ` as ${email.trim()}` : ''}.
            </p>
            <SignInPageLink url={signIn.url} />
          </div>
        ) : missingPath ? (
          <p className="text-xs text-muted-foreground">
            Choose Finish later, then edit this account to correct or clear the executable path.
          </p>
        ) : signInFailure || checkFailure ? (
          <>
            <RowError>{signInFailure ?? checkFailure}</RowError>
            {update ? <UpdateStatus update={update} provider={name} /> : null}
            {instance?.status === 'incompatible' && instance.manualUpdateCommand && !update?.manualCommand ? (
              <UpdateCommand provider={name} command={instance.manualUpdateCommand} />
            ) : null}
          </>
        ) : missing ? (
          <div className="flex flex-col gap-2 text-xs text-muted-foreground">
            <p>
              {command
                ? `Run this in a terminal, or follow the install guide. ${name} is checked again when you come back to this window.`
                : `Follow the install guide. ${name} is checked again when you come back to this window.`}
            </p>
            {command ? <CommandToCopy command={command} label={`Copy the ${name} install command`} /> : null}
          </div>
        ) : null}
      </div>
      <DialogFooter>
        {signIn?.running && id && onCancelSignIn ? (
          <Button variant="ghost" onClick={() => onCancelSignIn(id)}>
            Cancel sign-in
          </Button>
        ) : null}
        <Button variant={ready ? 'default' : 'ghost'} onClick={onClose}>
          {ready ? 'Done' : 'Finish later'}
        </Button>
        {!ready && id && missing ? (
          <>
            <Button variant="outline" onClick={() => onCheck(id)}>
              Check again
            </Button>
            {!missingPath ? (
              <Button asChild>
                <a href={installGuides[instance.provider]} target="_blank" rel="noreferrer">
                  Install guide
                  <ExternalLinkIcon />
                </a>
              </Button>
            ) : null}
          </>
        ) : !ready && id && !signIn?.running && (signInFailure || ((signedOut || rejected) && onSignIn)) ? (
          <Button onClick={() => start(id)}>{signInFailure ? 'Try again' : 'Sign in'}</Button>
        ) : !ready && id && checkFailure ? (
          <>
            <Button variant={updatable ? 'outline' : 'default'} disabled={updating} onClick={() => onCheck(id)}>
              Check again
            </Button>
            {updatable ? (
              <Button disabled={update.pending} onClick={() => onUpdate(id)}>
                {update.state === 'available' ? `Update to ${update.latestVersion}` : 'Try again'}
              </Button>
            ) : null}
          </>
        ) : null}
      </DialogFooter>
    </>
  )
}
