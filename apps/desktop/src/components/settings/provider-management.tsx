import { useRef, useState } from 'react'
import {
  ArrowRotateCwIcon,
  CheckCircleIcon,
  CircleDashedIcon,
  DotsHorizontalIcon,
  ExclamationMarkCircleIcon,
  ExternalLinkIcon,
  PlusIcon,
  UpgradeIcon,
  WarningIcon
} from '@/components/ui/icons'
import {
  agentName,
  agentStatusLabel,
  installCommands,
  openCodeCatalog
} from '@/components/onboarding/onboarding-wording'
import { Button } from '@/components/ui/button'
import { Field } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { PendingIcon } from '@/components/ui/pending-icon'
import { cn } from '@/lib/class-names'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
  DialogFooter
} from '@/components/ui/dialog'
import { SettingsGroup, SettingsNote, SettingsRow, SwitchRow } from './settings-rows'
import { IconButton } from '@/components/ui/icon-button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { AccountPathFields, AddProviderDialog, takesAccounts, type AddProviderStep } from './add-provider-dialog'
import { CommandToCopy, ProviderTile, RowError, SignInPageLink, UpdateCommand, UpdateStatus } from './provider-parts'
import type {
  ProviderEntryInput,
  ProviderEntryView,
  ProviderSaveResult,
  RemovedProviderView
} from './provider-management-view'
import { updateImpact } from '../status-bar/provider-update-wording'
import { installGuides, removalCosts, removalKeeps } from './provider-management-wording'

const statuses: Record<ProviderEntryView['status'], { icon: typeof CheckCircleIcon; className: string }> = {
  unchecked: { icon: CircleDashedIcon, className: 'text-muted-foreground' },
  checking: { icon: CircleDashedIcon, className: 'text-muted-foreground' },
  ready: { icon: CheckCircleIcon, className: 'text-status-success' },
  missing: { icon: CircleDashedIcon, className: 'text-muted-foreground' },
  'signed-out': { icon: ExclamationMarkCircleIcon, className: 'text-status-warning' },
  unsupported: { icon: WarningIcon, className: 'text-status-warning-text' },
  incompatible: { icon: ExclamationMarkCircleIcon, className: 'text-destructive' },
  failed: { icon: ExclamationMarkCircleIcon, className: 'text-status-warning' }
}

/** An instance's name tells instances of one provider apart; a provider with one instance is named alone. */
const instanceLabel = (instance: ProviderEntryView, instances: ProviderEntryView[]) =>
  instances.some((other) => other !== instance && other.provider === instance.provider)
    ? `${agentName[instance.provider]} · ${instance.name}`
    : agentName[instance.provider]

/** Keep long search paths and optional npm instructions out of the list until requested. */
function SetupDetails({ instance }: { instance: ProviderEntryView }) {
  const { provider, reason } = instance
  const command =
    instance.status === 'missing' &&
    !instance.profile?.executablePath &&
    (provider === 'Codex' || provider === 'Claude')
      ? installCommands[provider]
      : undefined
  if (!command && !reason) return null
  return (
    <details className="text-xs text-muted-foreground">
      <summary className="focus-ring w-fit cursor-default rounded-xs hover:text-foreground">
        {command ? 'Install command and details' : 'Check details'}
      </summary>
      {command ? (
        <div className="mt-2 flex flex-col gap-1">
          <span>If you use npm, run this in a terminal.</span>
          <CommandToCopy command={command} label={`Copy the ${agentName[instance.provider]} install command`} />
        </div>
      ) : null}
      {reason ? <p className="mt-2 select-text">{reason}</p> : null}
    </details>
  )
}

/** What can be done with one provider or account, behind its row's menu. */
function InstanceMenu({
  label,
  onAddAccount,
  onEdit,
  onRemove
}: {
  label: string
  onAddAccount?: () => void
  onEdit?: () => void
  onRemove?: () => void
}) {
  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        <IconButton size="sm" label={`Actions for ${label}`} tooltip="Actions" className="text-muted-foreground">
          <DotsHorizontalIcon />
        </IconButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        {onEdit ? <DropdownMenuItem onSelect={onEdit}>Edit…</DropdownMenuItem> : null}
        {onAddAccount ? <DropdownMenuItem onSelect={onAddAccount}>Add another account…</DropdownMenuItem> : null}
        {onRemove && (onEdit || onAddAccount) ? <DropdownMenuSeparator /> : null}
        {onRemove ? (
          <DropdownMenuItem variant="destructive" onSelect={onRemove}>
            Remove…
          </DropdownMenuItem>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

type Props = {
  instances: ProviderEntryView[]
  /** Providers the app comes with that the user removed; Add provider offers them first. */
  removed?: RemovedProviderView[]
  /** Adds a removed provider back; resolves to a refusal, if any. */
  onRestore?(id: string): Promise<string | undefined>
  onSave?(instance: ProviderEntryView | undefined, value: ProviderEntryInput): Promise<ProviderSaveResult>
  /** Runs the provider's own sign-in for an instance (GEN-223); resolves to a refusal, if any. */
  onSignIn?(id: string, email?: string): Promise<string | undefined>
  onCancelSignIn?(id: string): void
  /** Installs a missing provider with its maker's installer; resolves to a refusal, if any. */
  onInstall?(id: string): Promise<string | undefined>
  onCancelInstall?(id: string): void
  onRemove?(instance: ProviderEntryView): Promise<string | undefined>
  onCheck(id: string): void
  onRetryCheck?(id: string): void
  /** Runs this instance's update, or tries a failed or still-outdated one again (GEN-80, GEN-146). */
  onUpdate?(id: string): void
  onUpdateAll?(): void
  updateChecks?: { enabled: boolean; checking?: boolean; onChange(enabled: boolean): void }
}
export function ProviderManagement({
  instances,
  removed = [],
  onRestore,
  onSave,
  onRemove,
  onCheck,
  onRetryCheck,
  onUpdate,
  onUpdateAll,
  updateChecks,
  onSignIn,
  onCancelSignIn,
  onInstall,
  onCancelInstall
}: Props) {
  const [editing, setEditing] = useState<ProviderEntryView>()
  const [adding, setAdding] = useState<AddProviderStep>()
  const addButton = useRef<HTMLButtonElement>(null)
  const [removing, setRemoving] = useState<ProviderEntryView>()
  // A row's Sign in the engine refused, by instance: the reason stays on that row (GEN-245).
  const [signInRefusals, setSignInRefusals] = useState<Record<string, string>>({})
  // Do not bring back an old refusal if an account becomes unavailable again.
  const currentRefusals = Object.entries(signInRefusals).filter(([id]) =>
    instances.some((item) => item.id === id && !item.signIn?.running && !['ready', 'missing'].includes(item.status))
  )
  if (currentRefusals.length !== Object.keys(signInRefusals).length) {
    setSignInRefusals(Object.fromEntries(currentRefusals))
  }
  const signInFrom = async (id: string) => {
    if (!onSignIn) return
    setSignInRefusals((current) => {
      const next = { ...current }
      delete next[id]
      return next
    })
    const refusal = await onSignIn(id)
    if (refusal) setSignInRefusals((current) => ({ ...current, [id]: refusal }))
  }
  // An install the engine refused, by instance, until the next try or until it is installed.
  const [installRefusals, setInstallRefusals] = useState<Record<string, string | undefined>>({})
  const installFrom = async (id: string) => {
    setInstallRefusals((current) => ({ ...current, [id]: undefined }))
    const refusal = await onInstall?.(id)
    if (refusal) setInstallRefusals((current) => ({ ...current, [id]: refusal }))
  }
  const checkable = instances.filter(
    (instance) => instance.canCheck !== false && !instance.signIn?.running && !instance.install?.running
  )
  const checking = checkable.some((instance) => instance.status === 'checking')
  const updating = instances.some((instance) => instance.update?.state === 'updating')
  const available = instances.filter(({ update }) => update?.state === 'available' && !update.manualCommand)
  return (
    <>
      <SettingsGroup
        title="Providers"
        showTitle={false}
        description={
          instances.some((instance) => instance.status === 'missing' && !instance.profile?.executablePath)
            ? 'Install what is missing, or remove the providers you do not use.'
            : !instances.length
              ? 'Add a coding agent to start new work.'
              : 'ByteBite Code runs these command-line tools on this computer, with your own accounts. Ready means local checks passed. The provider confirms model access when you send a message.'
        }
        action={
          <div className="flex items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              disabled={!checkable.length || checking || updating}
              onClick={() => checkable.forEach((instance) => onCheck(instance.id))}
            >
              {checking ? <PendingIcon /> : <ArrowRotateCwIcon />}
              Check all
            </Button>
            {onSave && onRestore ? (
              <Button ref={addButton} variant="outline" size="sm" onClick={() => setAdding({ kind: 'choose' })}>
                <PlusIcon />
                Add provider
              </Button>
            ) : null}
          </div>
        }
      >
        {onUpdateAll && available.length > 0 ? (
          <div data-slot="provider-update-all">
            <SettingsRow
              label="Available CLI updates"
              description={updateImpact(available.map((instance) => agentName[instance.provider]))}
            >
              <Button
                variant="outline"
                size="sm"
                disabled={updateChecks?.checking || instances.some((instance) => instance.update?.pending)}
                onClick={onUpdateAll}
              >
                <UpgradeIcon />
                Update all
              </Button>
            </SettingsRow>
          </div>
        ) : null}
        {instances.length ? (
          instances.map((instance) => {
            const { provider } = instance
            const status = statuses[instance.status]
            const modelsListed = instance.provider === 'OpenCode' && instance.status === 'ready'
            const rejected = instance.status === 'failed' && instance.authenticationRejected
            const StatusIcon = status.icon
            const label = instanceLabel(instance, instances)
            const installing = !!instance.install?.running
            const retryCheck =
              onRetryCheck &&
              instance.canCheck !== false &&
              !instance.signIn?.running &&
              !installing &&
              ['failed', 'missing', 'signed-out'].includes(instance.status)
            const missing = instance.status === 'missing' && !instance.signIn?.running
            const installable = missing && !!onInstall && !instance.profile?.executablePath
            const installError =
              missing && !installing
                ? (installRefusals[instance.id] ??
                  (instance.install && (instance.install.error ?? `${agentName[provider]} was not installed.`)))
                : undefined
            const updatable =
              onUpdate && instance.update && !instance.update.manualCommand && instance.update.state !== 'updating'
            const signIn = instance.signIn
            const canSignIn =
              takesAccounts(provider) &&
              !!onSignIn &&
              !missing &&
              !signIn?.running &&
              (instance.status === 'signed-out' || rejected || !!signIn?.error)
            // A refusal is the latest word until the row signs in, a new sign-in runs or the account is ready.
            const signInRefusal =
              signIn?.running || instance.status === 'ready' || missing ? undefined : signInRefusals[instance.id]
            return (
              <div
                key={instance.id}
                role="group"
                aria-label={label}
                data-provider-instance={instance.id}
                data-provider-status={instance.status}
              >
                <SettingsRow
                  label={
                    <div className="flex items-start gap-3">
                      <ProviderTile mark={instance.mark} />
                      <div className="flex min-w-0 flex-1 flex-col gap-2">
                        <div className="flex min-w-0 flex-col">
                          <span className="truncate">{label}</span>
                          <span className="truncate font-mono text-xs text-muted-foreground">
                            {instance.command}
                            {instance.configDirectory ? ` · ${instance.configDirectory}` : ''}
                          </span>
                          {missing && instance.profile?.executablePath && onSave ? (
                            <span className="mt-0.5 text-xs text-muted-foreground">
                              Edit this account to correct or clear the executable path.
                            </span>
                          ) : null}
                          {signIn?.running ? null : missing || (instance.status === 'signed-out' && canSignIn) ? (
                            <SetupDetails instance={instance} />
                          ) : modelsListed ? (
                            <span className="mt-0.5 text-xs text-muted-foreground">{openCodeCatalog.detail}</span>
                          ) : instance.reason ? (
                            <span className="mt-0.5 text-xs text-muted-foreground">{instance.reason}</span>
                          ) : null}
                          {instance.catalogStale && instance.catalog.length ? (
                            <details className="mt-0.5 text-xs text-muted-foreground">
                              <summary className="focus-ring w-fit cursor-pointer rounded-xs">
                                Last known models ({instance.catalog.length}) · Refresh required
                              </summary>
                              <p className="max-h-32 overflow-y-auto select-text">{instance.catalog.join(', ')}</p>
                            </details>
                          ) : null}
                        </div>
                        {instance.update ? (
                          <UpdateStatus update={instance.update} provider={agentName[instance.provider]} />
                        ) : null}
                        {instance.manualUpdateCommand && !instance.update?.manualCommand ? (
                          <UpdateCommand
                            provider={agentName[instance.provider]}
                            command={instance.manualUpdateCommand}
                          />
                        ) : null}
                        {installError ? <RowError>{installError}</RowError> : null}
                        {signInRefusal ? <RowError>{signInRefusal}</RowError> : null}
                        {signIn && (signIn.running || (!signInRefusal && !missing)) ? (
                          <SignInStatus
                            signIn={signIn}
                            provider={agentName[instance.provider]}
                            onCancel={onCancelSignIn ? () => onCancelSignIn(instance.id) : undefined}
                          />
                        ) : null}
                        {installing || missing || updatable || retryCheck || canSignIn ? (
                          <span className="flex flex-wrap gap-2">
                            {installing && onCancelInstall ? (
                              <Button
                                variant="outline"
                                size="sm"
                                aria-label={`Cancel installing ${label}`}
                                onClick={() => onCancelInstall(instance.id)}
                              >
                                Cancel
                              </Button>
                            ) : installable && !installing ? (
                              <Button
                                variant="outline"
                                size="sm"
                                aria-label={`Install ${label}`}
                                onClick={() => void installFrom(instance.id)}
                              >
                                {installError ? 'Try again' : 'Install'}
                              </Button>
                            ) : null}
                            {missing && !installing && (!installable || installError) ? (
                              <Button asChild variant="outline" size="sm">
                                <a
                                  href={installGuides[instance.provider]}
                                  aria-label={`Install guide for ${label}`}
                                  target="_blank"
                                  rel="noreferrer"
                                >
                                  Install guide
                                  <ExternalLinkIcon />
                                </a>
                              </Button>
                            ) : null}
                            {canSignIn ? (
                              <Button variant="outline" size="sm" onClick={() => void signInFrom(instance.id)}>
                                Sign in
                              </Button>
                            ) : null}
                            {retryCheck ? (
                              <Button
                                variant="outline"
                                size="sm"
                                disabled={instance.update?.state === 'updating'}
                                onClick={() => onRetryCheck(instance.id)}
                              >
                                Check again
                              </Button>
                            ) : null}
                            {updatable ? (
                              <Button
                                variant="outline"
                                size="sm"
                                disabled={instance.update!.pending}
                                onClick={() => onUpdate(instance.id)}
                              >
                                {instance.update!.state === 'available'
                                  ? `Update to ${instance.update!.latestVersion}`
                                  : 'Try again'}
                              </Button>
                            ) : null}
                          </span>
                        ) : null}
                      </div>
                    </div>
                  }
                  align="start"
                >
                  <span className="flex items-center gap-3">
                    <span className="flex min-h-control-sm items-center gap-1.5 text-xs text-foreground">
                      {signIn?.running || installing || instance.status === 'checking' ? (
                        <PendingIcon className="size-3.5" />
                      ) : (
                        <StatusIcon className={cn('size-3.5', status.className)} />
                      )}
                      {signIn?.running
                        ? 'Signing in…'
                        : installing
                          ? 'Installing…'
                          : modelsListed
                            ? openCodeCatalog.label
                            : rejected
                              ? 'Authentication failed'
                              : agentStatusLabel[instance.status]}
                      {instance.version && !instance.catalogStale ? (
                        <span className="text-muted-foreground tabular-nums">{instance.version}</span>
                      ) : null}
                    </span>
                    {onSave || onRemove ? (
                      <InstanceMenu
                        label={label}
                        onAddAccount={
                          onSave && onRestore && takesAccounts(provider)
                            ? () => setAdding({ kind: 'account', provider })
                            : undefined
                        }
                        onEdit={onSave && instance.profile ? () => setEditing(instance) : undefined}
                        onRemove={onRemove ? () => setRemoving(instance) : undefined}
                      />
                    ) : null}
                  </span>
                </SettingsRow>
              </div>
            )
          })
        ) : (
          <SettingsNote>No providers in your list. Your saved sessions stay here to read.</SettingsNote>
        )}
      </SettingsGroup>
      {updateChecks ? (
        <SettingsGroup title="Provider updates">
          <SwitchRow
            label="Check for provider updates"
            description="Checks automatically. You choose when to install."
            checked={updateChecks.enabled}
            onChange={updateChecks.onChange}
          />
        </SettingsGroup>
      ) : null}
      {editing && onSave ? (
        <AccountEditor
          key={editing.id}
          value={{ ...editing, command: editing.profile?.executablePath ?? '' }}
          identityLocked={instances.find((entry) => entry.id === editing.id)?.identityLocked ?? editing.identityLocked}
          onClose={() => setEditing(undefined)}
          onSave={async (value) => (await onSave(editing, value)).error}
        />
      ) : null}
      {adding && onSave && onRestore ? (
        <AddProviderDialog
          initialStep={adding}
          instances={instances}
          removed={removed}
          onRestore={onRestore}
          onSave={(value) => onSave(undefined, value)}
          onSignIn={onSignIn}
          onCancelSignIn={onCancelSignIn}
          onCheck={onRetryCheck ?? onCheck}
          onUpdate={onUpdate}
          onClose={() => setAdding(undefined)}
        />
      ) : null}
      {removing && onRemove ? (
        <RemoveProviderDialog
          name={instanceLabel(removing, instances)}
          account={!!removing.profile}
          sessionCount={removing.sessionCount}
          onRemoved={() => addButton.current?.focus()}
          onClose={() => setRemoving(undefined)}
          onRemove={() => onRemove(removing)}
        />
      ) : null}
    </>
  )
}

/** Removing says what stays and what stops, then hands focus to where the provider can be added back. */
export function RemoveProviderDialog({
  name,
  account,
  sessionCount = 0,
  onRemoved,
  onClose,
  onRemove
}: {
  name: string
  /** An account the user added, which cannot come back as itself. */
  account: boolean
  sessionCount?: number
  onRemoved?(): void
  onClose(): void
  onRemove(): Promise<string | undefined>
}) {
  const [error, setError] = useState<string>()
  const [saving, setSaving] = useState(false)
  const removed = useRef(false)
  const costs = removalCosts(account, sessionCount)
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !saving) onClose()
      }}
    >
      <DialogContent
        onCloseAutoFocus={(event) => {
          // The row that opened this is gone.
          if (!removed.current || !onRemoved) return
          event.preventDefault()
          onRemoved()
        }}
      >
        <DialogHeader>
          <DialogTitle>Remove {name}?</DialogTitle>
          <DialogDescription asChild>
            <div className="flex flex-col gap-2">
              <p>{removalKeeps(account)}</p>
              {costs ? <p className="text-foreground">{costs}</p> : null}
            </div>
          </DialogDescription>
        </DialogHeader>
        {error ? <RowError>{error}</RowError> : null}
        <DialogFooter>
          <Button variant="ghost" disabled={saving} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="destructive"
            disabled={saving}
            onClick={async () => {
              setSaving(true)
              try {
                const failure = await onRemove()
                removed.current = !failure
                if (failure) setError(failure)
                else onClose()
              } catch (failure) {
                setError(String(failure))
              } finally {
                setSaving(false)
              }
            }}
          >
            {saving ? 'Removing…' : 'Remove'}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

/** Name, provider and paths of an account the user added. */
export function AccountEditor({
  value,
  identityLocked = false,
  initialError,
  onSave,
  onClose
}: {
  value: ProviderEntryInput
  identityLocked?: boolean
  initialError?: string
  onSave(value: ProviderEntryInput): Promise<string | undefined>
  onClose(): void
}) {
  const [input, setInput] = useState(value)
  const [error, setError] = useState(initialError)
  const [saving, setSaving] = useState(false)
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !saving) onClose()
      }}
    >
      <DialogContent>
        <form
          onSubmit={async (event) => {
            event.preventDefault()
            if (saving) return
            if (
              identityLocked &&
              (input.provider !== value.provider || input.configDirectory !== value.configDirectory)
            ) {
              setError('Sessions now use this account. Reopen this window before changing its settings.')
              return
            }
            setSaving(true)
            try {
              const error = await onSave(input)
              setError(error)
              if (!error) onClose()
            } catch (error) {
              setError(String(error))
            } finally {
              setSaving(false)
            }
          }}
          className="space-y-4"
        >
          <DialogHeader>
            <DialogTitle>Edit account</DialogTitle>
            <DialogDescription>The sign-in stays with the provider, in the configuration directory.</DialogDescription>
          </DialogHeader>
          <Field label="Name">
            <Input
              aria-label="Account name"
              autoFocus
              value={input.name}
              onChange={(event) => setInput({ ...input, name: event.target.value })}
            />
          </Field>
          <Field label="Provider">
            <NativeSelect
              aria-label="Account provider"
              disabled={identityLocked}
              value={input.provider}
              onChange={(event) =>
                setInput({ ...input, provider: event.target.value as ProviderEntryInput['provider'], command: '' })
              }
            >
              <option>Codex</option>
              <option value="Claude">Claude Code</option>
            </NativeSelect>
          </Field>
          <AccountPathFields
            input={input}
            identityLocked={identityLocked}
            directoryPlaceholder="Existing absolute directory"
            onChange={setInput}
          />
          {identityLocked ? (
            <p className="text-xs text-muted-foreground">
              Sessions use this account. Add another account to use a different provider or configuration directory.
            </p>
          ) : null}
          {error ? <RowError>{error}</RowError> : null}
          <DialogFooter>
            <Button type="button" variant="ghost" disabled={saving} onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" disabled={saving || !input.name.trim() || !input.configDirectory.trim()}>
              {saving ? 'Saving…' : 'Save'}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}

/** A sign-in started from the app, under the instance's details (GEN-223). */
function SignInStatus({
  signIn,
  provider,
  onCancel
}: {
  signIn: NonNullable<ProviderEntryView['signIn']>
  provider: string
  onCancel?: () => void
}) {
  if (!signIn.running) return <RowError>{signIn.error ?? `${provider} sign-in did not finish.`}</RowError>
  return (
    <div className="flex flex-col gap-1.5 text-xs">
      <p className="flex items-center gap-1.5 text-foreground" aria-live="polite">
        Finish signing in to {provider} in your browser.
      </p>
      <span className="flex flex-wrap items-center gap-3">
        <SignInPageLink url={signIn.url} />
        {onCancel ? (
          <Button variant="outline" size="xs" onClick={onCancel}>
            Cancel sign-in
          </Button>
        ) : null}
      </span>
    </div>
  )
}
