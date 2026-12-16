import { useEffect, useRef, useState, type ReactNode } from 'react'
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
import { agentName, installCommands, openCodeCatalog } from '@/components/onboarding/onboarding-wording'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { CopyButton } from '@/components/session-timeline/copy-button'
import { Button } from '@/components/ui/button'
import { Field } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { PendingIcon } from '@/components/ui/pending-icon'
import { Switch } from '@/components/ui/switch'
import { cn } from '@/lib/class-names'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
  DialogFooter
} from '@/components/ui/dialog'
import { SettingsGroup, SettingsNote, SettingsRow } from './settings-rows'
import { IconButton } from '@/components/ui/icon-button'
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import type {
  ProviderEntryInput,
  ProviderEntryUpdateView,
  ProviderEntryView,
  ProviderSaveResult
} from './provider-management-view'
import { outdatedUpdateLabel, updateImpact } from '../status-bar/provider-update-wording'
import { installGuides } from './provider-management-wording'

/** Each status as the row names it, after the compact list the owner chose as the M1 reference. */
const statuses: Record<
  ProviderEntryView['status'],
  { icon: typeof CheckCircleIcon; className: string; label: string }
> = {
  unchecked: { icon: CircleDashedIcon, className: 'text-muted-foreground', label: 'Not checked' },
  checking: { icon: CircleDashedIcon, className: 'text-muted-foreground', label: 'Checking…' },
  ready: { icon: CheckCircleIcon, className: 'text-status-success', label: 'Ready' },
  missing: { icon: CircleDashedIcon, className: 'text-muted-foreground', label: 'CLI not found' },
  'signed-out': { icon: ExclamationMarkCircleIcon, className: 'text-status-warning', label: 'Not signed in' },
  unsupported: { icon: WarningIcon, className: 'text-status-warning-text', label: 'Unsupported version' },
  incompatible: { icon: ExclamationMarkCircleIcon, className: 'text-destructive', label: 'Known broken version' },
  failed: { icon: ExclamationMarkCircleIcon, className: 'text-status-warning', label: 'Check failed' }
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

/** Edit and Remove for one instance, behind its row's menu. */
function InstanceMenu({ label, onEdit, onRemove }: { label: string; onEdit?: () => void; onRemove?: () => void }) {
  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        <IconButton size="sm" label={`Actions for ${label}`} tooltip="Actions" className="text-muted-foreground">
          <DotsHorizontalIcon />
        </IconButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        {onEdit ? <DropdownMenuItem onSelect={onEdit}>Edit…</DropdownMenuItem> : null}
        {onRemove ? (
          <DropdownMenuItem variant="destructive" onSelect={onRemove}>
            Remove…
          </DropdownMenuItem>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

const empty: ProviderEntryInput = { provider: 'Codex', name: '', command: 'codex', configDirectory: '' }

type Props = {
  instances: ProviderEntryView[]
  namedProfiles?: boolean
  onSave?(instance: ProviderEntryView | undefined, value: ProviderEntryInput): Promise<ProviderSaveResult>
  /** Runs the provider's own sign-in for an instance (GEN-223); resolves to a refusal, if any. */
  onSignIn?(id: string, email?: string): Promise<string | undefined>
  onCancelSignIn?(id: string): void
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
  namedProfiles,
  onSave,
  onRemove,
  onCheck,
  onRetryCheck,
  onUpdate,
  onUpdateAll,
  updateChecks,
  onSignIn,
  onCancelSignIn
}: Props) {
  const [editing, setEditing] = useState<ProviderEntryView | 'new'>()
  // An account just added without paths: its profile, and the email for its sign-in (GEN-223).
  const [added, setAdded] = useState<{ profileId: string; email?: string }>()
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
  const checkable = instances.filter((instance) => instance.canCheck !== false && !instance.signIn?.running)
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
            ? 'Install missing command-line tools in a terminal, then check again.'
            : 'ByteBite Code uses the command-line tools on this computer. Ready means local checks passed. The provider confirms model access when you send a message.'
        }
        action={
          <div className="flex items-center gap-1">
            <Button
              variant="ghost"
              size="sm"
              disabled={!checkable.length || checking || updating}
              onClick={() => checkable.forEach((instance) => onCheck(instance.id))}
            >
              {checking ? <PendingIcon /> : <ArrowRotateCwIcon />}
              Check all
            </Button>
            {onSave ? (
              <Button variant="outline" size="sm" onClick={() => setEditing('new')}>
                <PlusIcon />
                {namedProfiles ? 'Add account' : 'Add instance'}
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
            const status = statuses[instance.status]
            const modelsListed = instance.provider === 'OpenCode' && instance.status === 'ready'
            const rejected = instance.status === 'failed' && instance.authenticationRejected
            const StatusIcon = status.icon
            const label = instanceLabel(instance, instances)
            const retryCheck =
              onRetryCheck &&
              instance.canCheck !== false &&
              !instance.signIn?.running &&
              ['failed', 'missing', 'signed-out'].includes(instance.status)
            const missing = instance.status === 'missing' && !instance.signIn?.running
            const manageable = !namedProfiles || !!instance.profile
            const updatable =
              onUpdate && instance.update && !instance.update.manualCommand && instance.update.state !== 'updating'
            const signIn = instance.signIn
            // Any instance can sign in, including the default one in the provider's own directory.
            const canSignIn =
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
                      <span
                        aria-hidden="true"
                        className="flex size-control-sm shrink-0 items-center justify-center rounded-md bg-muted"
                      >
                        <ProviderMark provider={instance.mark} />
                      </span>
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
                          {signIn?.running ? null : missing || (instance.status === 'signed-out' && onSignIn) ? (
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
                        {signInRefusal ? <RowError>{signInRefusal}</RowError> : null}
                        {signIn && (signIn.running || (!signInRefusal && !missing)) ? (
                          <SignInStatus
                            signIn={signIn}
                            provider={agentName[instance.provider]}
                            onCancel={onCancelSignIn ? () => onCancelSignIn(instance.id) : undefined}
                          />
                        ) : null}
                        {missing || updatable || retryCheck || canSignIn ? (
                          <span className="flex flex-wrap gap-2">
                            {missing ? (
                              <Button asChild variant="outline" size="xs">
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
                              <Button variant="outline" size="xs" onClick={() => void signInFrom(instance.id)}>
                                Sign in
                              </Button>
                            ) : null}
                            {retryCheck ? (
                              <Button
                                variant={missing || canSignIn ? 'ghost' : 'outline'}
                                size="xs"
                                disabled={instance.update?.state === 'updating'}
                                onClick={() => onRetryCheck(instance.id)}
                              >
                                Check again
                              </Button>
                            ) : null}
                            {updatable ? (
                              <Button
                                variant="outline"
                                size="xs"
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
                >
                  <span className="flex shrink-0 items-center gap-3 self-start">
                    <span className="flex min-h-control-sm items-center gap-1.5 text-xs text-foreground">
                      {signIn?.running || instance.status === 'checking' ? (
                        <PendingIcon className="size-3.5" />
                      ) : (
                        <StatusIcon className={cn('size-3.5', status.className)} />
                      )}
                      {signIn?.running
                        ? 'Signing in…'
                        : modelsListed
                          ? openCodeCatalog.label
                          : rejected
                            ? 'Authentication failed'
                            : status.label}
                      {instance.version && !instance.catalogStale ? (
                        <span className="text-muted-foreground tabular-nums">{instance.version}</span>
                      ) : null}
                    </span>
                    {manageable && (onSave || onRemove) ? (
                      <InstanceMenu
                        label={label}
                        onEdit={onSave ? () => setEditing(instance) : undefined}
                        onRemove={onRemove ? () => setRemoving(instance) : undefined}
                      />
                    ) : null}
                  </span>
                </SettingsRow>
              </div>
            )
          })
        ) : (
          <SettingsNote>Add a provider instance to start new work. Saved sessions remain available.</SettingsNote>
        )}
        {updateChecks ? (
          <SettingsRow
            label="Check for provider updates"
            description="Check automatically. You choose when to install updates."
          >
            <Switch
              aria-label="Check for provider updates"
              checked={updateChecks.enabled}
              onCheckedChange={updateChecks.onChange}
            />
          </SettingsRow>
        ) : null}
      </SettingsGroup>
      {editing && onSave ? (
        <ProviderInstanceEditor
          key={editing === 'new' ? 'new' : editing.id}
          value={
            namedProfiles
              ? {
                  ...(editing === 'new' ? empty : editing),
                  command: editing === 'new' ? '' : (editing.profile?.executablePath ?? '')
                }
              : editing === 'new'
                ? empty
                : editing
          }
          namedProfile={namedProfiles}
          identityLocked={
            editing !== 'new' &&
            (instances.find((entry) => entry.id === editing.id)?.identityLocked ?? editing.identityLocked)
          }
          editing={editing !== 'new'}
          onClose={() => setEditing(undefined)}
          onSave={async (value) => {
            const result = await onSave(editing === 'new' ? undefined : editing, value)
            // A new account signs in next, in its own step (GEN-223).
            if (!result.error && editing === 'new' && namedProfiles && onSignIn && result.profileId)
              setAdded({ profileId: result.profileId, email: value.email })
            return result.error
          }}
        />
      ) : null}
      {added && onSignIn ? (
        <AccountSignInDialog
          instance={instances.find((instance) => instance.profile?.id === added.profileId)}
          email={added.email}
          onSignIn={onSignIn}
          onCancelSignIn={onCancelSignIn}
          onCheck={onRetryCheck ?? onCheck}
          onClose={() => setAdded(undefined)}
        />
      ) : null}
      {removing && onRemove ? (
        <RemoveProviderInstanceDialog
          name={`${removing.provider} · ${removing.name}`}
          onClose={() => setRemoving(undefined)}
          onRemove={() => onRemove(removing)}
        />
      ) : null}
    </>
  )
}

export function RemoveProviderInstanceDialog({
  name,
  onClose,
  onRemove
}: {
  name: string
  onClose(): void
  onRemove(): Promise<string | undefined>
}) {
  const [error, setError] = useState<string>()
  const [saving, setSaving] = useState(false)
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !saving) onClose()
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Remove provider instance?</DialogTitle>
          <DialogDescription>
            {name}. Saved history stays available. Sessions using this instance will be unable to continue.
          </DialogDescription>
        </DialogHeader>
        {error ? (
          <p role="alert" className="text-row text-destructive">
            {error}
          </p>
        ) : null}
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
                if (failure) setError(failure)
                else onClose()
              } catch (failure) {
                setError(String(failure))
              } finally {
                setSaving(false)
              }
            }}
          >
            {saving ? 'Removing…' : 'Remove instance'}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

export function ProviderInstanceEditor({
  value,
  editing = false,
  identityLocked = false,
  namedProfile = false,
  initialError,
  onSave,
  onClose
}: {
  value: ProviderEntryInput
  editing?: boolean
  identityLocked?: boolean
  namedProfile?: boolean
  initialError?: string
  onSave(value: ProviderEntryInput): Promise<string | undefined>
  onClose(): void
}) {
  const [input, setInput] = useState(value)
  const [error, setError] = useState(initialError)
  const [saving, setSaving] = useState(false)
  // A new named account needs only a name: the app finds the CLI and keeps its directory (GEN-223).
  const account = namedProfile && !editing
  const pathFields = (
    <>
      <Field label={namedProfile ? 'Executable path' : 'Command'}>
        <Input
          aria-label={namedProfile ? 'Provider executable path' : 'Provider command'}
          placeholder={account ? 'Found automatically' : namedProfile ? 'Find an installed executable' : undefined}
          disabled={identityLocked && !namedProfile}
          value={input.command}
          onChange={(event) => setInput({ ...input, command: event.target.value })}
        />
      </Field>
      <Field label="Configuration directory">
        <Input
          aria-label="Configuration directory"
          disabled={identityLocked}
          value={input.configDirectory}
          placeholder={
            account ? 'Created by ByteBite Code' : namedProfile ? 'Existing absolute directory' : 'Provider default'
          }
          onChange={(event) => setInput({ ...input, configDirectory: event.target.value })}
        />
      </Field>
    </>
  )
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
              (input.provider !== value.provider ||
                input.configDirectory !== value.configDirectory ||
                (!namedProfile && input.command !== value.command))
            ) {
              setError('Sessions now use this instance. Reopen the editor before changing its settings.')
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
            <DialogTitle>
              {editing ? 'Edit provider instance' : namedProfile ? 'Add account' : 'Add provider instance'}
            </DialogTitle>
            <DialogDescription>
              {account
                ? 'Each account has its own sign-in. You sign in with the provider in your browser next.'
                : 'A named provider command and configuration. Credentials stay with the provider.'}
            </DialogDescription>
          </DialogHeader>
          <Field label="Name">
            <Input
              aria-label="Instance name"
              autoFocus
              placeholder={account ? 'e.g. Personal or Work' : undefined}
              value={input.name}
              onChange={(event) => setInput({ ...input, name: event.target.value })}
            />
          </Field>
          <Field label="Provider">
            <NativeSelect
              aria-label="Instance provider"
              disabled={identityLocked}
              value={input.provider}
              onChange={(event) => {
                const provider = event.target.value as ProviderEntryInput['provider']
                setInput({ ...input, provider, command: namedProfile ? '' : provider === 'Codex' ? 'codex' : 'claude' })
              }}
            >
              <option>Codex</option>
              <option value="Claude">Claude Code</option>
            </NativeSelect>
          </Field>
          {account && input.provider === 'Claude' ? (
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
          {account ? (
            <details className="group text-row">
              <summary className="focus-ring w-fit cursor-default rounded-xs text-muted-foreground">Advanced</summary>
              <div className="mt-3 space-y-4">{pathFields}</div>
            </details>
          ) : (
            pathFields
          )}
          {identityLocked ? (
            <p className="text-xs text-muted-foreground">
              {namedProfile
                ? 'Sessions use this instance. Create a new instance to use a different provider or configuration directory.'
                : 'Sessions use this instance. Create a new instance to change its provider, command or configuration.'}
            </p>
          ) : null}
          {error ? (
            <p role="alert" className="text-row text-destructive">
              {error}
            </p>
          ) : null}
          <DialogFooter>
            <Button type="button" variant="ghost" disabled={saving} onClick={onClose}>
              Cancel
            </Button>
            <Button
              type="submit"
              disabled={
                saving ||
                !input.name.trim() ||
                (!account && !(namedProfile ? input.configDirectory.trim() : input.command.trim()))
              }
            >
              {saving ? 'Saving…' : account ? 'Continue' : 'Save instance'}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}

/**
 * Where this instance's update stands, under its details (GEN-137): a newer version, the
 * installer's latest line while it runs, its last output after a failure, a version still old
 * after updating (GEN-146), or the command to run for an install ByteBite Code cannot update.
 */
function UpdateStatus({ update, provider }: { update: ProviderEntryUpdateView; provider: string }) {
  const command = update.manualCommand ?? update.fallbackCommand
  return (
    <div className="flex flex-col gap-2 text-xs">
      <p className="flex items-center gap-1.5 text-foreground">
        {update.state === 'updating' ? (
          <PendingIcon className="size-3.5" />
        ) : update.state === 'failed' ? (
          <ExclamationMarkCircleIcon className="size-3.5 text-destructive" />
        ) : update.state === 'outdated' ? (
          <WarningIcon className="size-3.5 text-status-warning-text" />
        ) : (
          <UpgradeIcon className="size-3.5" />
        )}
        {update.state === 'updating'
          ? `Updating to ${update.latestVersion}`
          : update.state === 'failed'
            ? `Update to ${update.latestVersion} failed`
            : update.state === 'outdated'
              ? outdatedUpdateLabel(provider, !!update.versionUnverified)
              : `Update available: ${update.latestVersion}`}
      </p>
      {update.state === 'updating' && update.output ? (
        <p className="truncate font-mono text-muted-foreground" aria-live="polite">
          {update.output}
        </p>
      ) : null}
      {/* A failure's output, or a note added to a finished install (a failed cleanup, an
          unverified version), which never replaces its result. */}
      {(update.state === 'failed' || update.state === 'outdated') && update.output ? (
        <pre
          tabIndex={0}
          aria-label="Installer output"
          className="surface-inset focus-ring max-h-32 overflow-auto px-3 py-2 font-mono whitespace-pre-wrap wrap-break-word text-muted-foreground"
        >
          {update.output}
        </pre>
      ) : null}
      {command && update.state !== 'updating' ? (
        <UpdateCommand
          provider={provider}
          command={command}
          fallback={update.state === 'failed' || (update.state === 'outdated' && !update.manualCommand)}
        />
      ) : null}
    </div>
  )
}

function UpdateCommand({ provider, command, fallback }: { provider: string; command: string; fallback?: boolean }) {
  return (
    <div className="flex flex-col gap-1 text-xs">
      <span className="text-muted-foreground">
        {fallback ? 'Update it with its installer:' : 'ByteBite Code cannot update this install. Run:'}
      </span>
      <CommandToCopy command={command} label={`Copy the ${provider} update command`} />
    </div>
  )
}

function CommandToCopy({ command, label }: { command: string; label: string }) {
  return (
    <div className="surface-inset flex min-w-0 items-center gap-1 py-0.5 pr-0.5 pl-3">
      <code className="min-w-0 flex-1 py-1 font-mono wrap-anywhere text-foreground select-text">{command}</code>
      <CopyButton text={command} label={label} />
    </div>
  )
}

/** The way back to a sign-in the CLI opened in the browser, when it printed its address. */
function SignInPageLink({ url }: { url: string | null }) {
  if (!url) return null
  return (
    <a className="w-fit rounded-xs text-foreground underline focus-ring" href={url} target="_blank" rel="noreferrer">
      Open sign-in page
    </a>
  )
}

/** Why an action on the row did not happen, under the instance's details. */
function RowError({ children }: { children: ReactNode }) {
  return (
    <p role="alert" className="flex items-start gap-1.5 text-xs text-foreground">
      <ExclamationMarkCircleIcon className="mt-px size-3.5 shrink-0 text-destructive" />
      {children}
    </p>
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

/**
 * The step after adding an account (GEN-223): the provider's own sign-in starts at once and the
 * dialog follows it until the account checks as ready. Closing leaves a running sign-in going;
 * its row in Providers keeps showing it.
 */
export function AccountSignInDialog({
  instance,
  email,
  onSignIn,
  onCancelSignIn,
  onCheck,
  onClose
}: {
  instance?: ProviderEntryView
  email?: string
  onSignIn(id: string, email?: string): Promise<string | undefined>
  onCancelSignIn?(id: string): void
  onCheck?(id: string): void
  onClose(): void
}) {
  const [refusal, setRefusal] = useState<string>()
  const started = useRef(false)
  const start = (id: string) => {
    setRefusal(undefined)
    void onSignIn(id, email).then(setRefusal)
  }
  const instanceId = instance?.id
  useEffect(() => {
    if (!instanceId || started.current) return
    started.current = true
    start(instanceId)
    // Starts once, when the saved account first appears.
  }, [instanceId])
  const signIn = instance?.signIn
  // The check before the sign-in starts reads signed out; only the one after it counts.
  const [signedIn, setSignedIn] = useState(false)
  useEffect(() => {
    if (signIn?.running) setSignedIn(true)
  }, [signIn?.running])
  const ready = instance?.status === 'ready' && !signIn
  // The sign-in finished but the account's check did not pass: say why instead of waiting on.
  const checkFailure =
    signedIn && !signIn && instance && !['ready', 'checking', 'unchecked'].includes(instance.status)
      ? (instance.reason ?? 'The account check failed.')
      : undefined
  const failure = refusal ?? (signIn && !signIn.running ? signIn.error : undefined) ?? checkFailure
  const provider = instance ? agentName[instance.provider] : 'the provider'
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>
            {instance ? `Sign in to ${agentName[instance.provider]} · ${instance.name}` : 'Sign in'}
          </DialogTitle>
          <DialogDescription>
            {email?.trim()
              ? `Continue as ${email.trim()} on the sign-in page.`
              : 'Choose the account on the sign-in page.'}
          </DialogDescription>
        </DialogHeader>
        <div className="flex min-h-control-sm flex-col gap-2 text-row" aria-live="polite">
          {ready ? (
            <p className="flex items-center gap-2 text-foreground">
              <CheckCircleIcon className="size-4 text-status-success" />
              Signed in. Local checks passed.
            </p>
          ) : failure ? (
            <p role="alert" className="flex items-start gap-2 text-foreground">
              <ExclamationMarkCircleIcon className="mt-0.5 size-4 shrink-0 text-destructive" />
              {failure}
            </p>
          ) : signIn?.running ? (
            <>
              <p className="flex items-center gap-2 text-foreground">
                <PendingIcon className="size-4" />
                Finish signing in to {provider} in your browser.
              </p>
              <SignInPageLink url={signIn.url} />
            </>
          ) : (
            <p className="flex items-center gap-2 text-muted-foreground">
              <PendingIcon className="size-4" />
              {instance?.status === 'checking' ? 'Checking the account…' : 'Preparing the account…'}
            </p>
          )}
        </div>
        <DialogFooter>
          {signIn?.running && instance && onCancelSignIn ? (
            <Button variant="ghost" onClick={() => onCancelSignIn(instance.id)}>
              Cancel sign-in
            </Button>
          ) : null}
          {checkFailure && !refusal && instance && onCheck ? (
            <Button variant="outline" onClick={() => onCheck(instance.id)}>
              Check again
            </Button>
          ) : failure && instance ? (
            <Button variant="outline" onClick={() => start(instance.id)}>
              Try again
            </Button>
          ) : null}
          <Button variant={ready ? 'default' : 'ghost'} onClick={onClose}>
            {ready ? 'Done' : 'Finish later'}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
