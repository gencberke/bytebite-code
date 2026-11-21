import { useState } from 'react'
import {
  CircleAlert,
  CircleArrowUp,
  CircleCheck,
  CircleDashed,
  Ellipsis,
  Plus,
  RefreshCw,
  TriangleAlert
} from 'lucide-react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { CopyButton } from '@/components/session-timeline/copy-button'
import { Button } from '@/components/ui/button'
import { Field } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Spinner } from '@/components/ui/spinner'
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
import type { ProviderEntryInput, ProviderEntryUpdateView, ProviderEntryView } from './provider-management-view'
import { outdatedUpdateLabel } from '../status-bar/provider-update-wording'

/** Each status as the row names it, after the compact list the owner chose as the M1 reference. */
const statuses: Record<ProviderEntryView['status'], { icon: typeof CircleCheck; className: string; label: string }> = {
  unchecked: { icon: CircleDashed, className: 'text-muted-foreground', label: 'Not checked' },
  checking: { icon: CircleDashed, className: 'text-muted-foreground', label: 'Checking…' },
  ready: { icon: CircleCheck, className: 'text-status-success', label: 'Ready' },
  missing: { icon: CircleDashed, className: 'text-muted-foreground', label: 'Not found' },
  'signed-out': { icon: CircleAlert, className: 'text-status-warning', label: 'Not signed in' },
  unsupported: { icon: TriangleAlert, className: 'text-status-warning-text', label: 'Unsupported version' },
  incompatible: { icon: CircleAlert, className: 'text-destructive', label: 'Known broken version' },
  failed: { icon: CircleAlert, className: 'text-status-warning', label: 'Check failed' }
}

/** An instance's name tells instances of one provider apart; a provider with one instance is named alone. */
const instanceLabel = (instance: ProviderEntryView, instances: ProviderEntryView[]) =>
  instances.some((other) => other !== instance && other.provider === instance.provider)
    ? `${instance.mark.name} · ${instance.name}`
    : instance.mark.name

/** Edit and Remove for one instance, behind its row's menu. */
function InstanceMenu({ label, onEdit, onRemove }: { label: string; onEdit?: () => void; onRemove?: () => void }) {
  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        <IconButton size="sm" label={`Actions for ${label}`} tooltip="Actions" className="text-muted-foreground">
          <Ellipsis />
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
  onSave?(instance: ProviderEntryView | undefined, value: ProviderEntryInput): Promise<string | undefined>
  onRemove?(instance: ProviderEntryView): Promise<string | undefined>
  onCheck(id: string): void
  onRetryCheck?(id: string): void
  /** Runs this instance's update, or tries a failed or still-outdated one again (GEN-80, GEN-146). */
  onUpdate?(id: string): void
  updateChecks?: { enabled: boolean; onChange(enabled: boolean): void }
}
/** Pending J01 instance management; the existing read-only provider fixtures remain intact. */
export function ProviderManagement({
  instances,
  namedProfiles,
  onSave,
  onRemove,
  onCheck,
  onRetryCheck,
  onUpdate,
  updateChecks
}: Props) {
  const [editing, setEditing] = useState<ProviderEntryView | 'new'>()
  const [removing, setRemoving] = useState<ProviderEntryView>()
  const checkable = instances.filter((instance) => instance.canCheck !== false)
  const checking = checkable.some((instance) => instance.status === 'checking')
  const updating = instances.some((instance) => instance.update?.state === 'updating')
  return (
    <>
      <SettingsGroup
        title="Providers"
        description="ByteBite Code uses the providers installed and signed in on this computer."
        action={
          <div className="flex items-center gap-1">
            <Button
              variant="ghost"
              size="sm"
              disabled={!checkable.length || checking || updating}
              onClick={() => checkable.forEach((instance) => onCheck(instance.id))}
            >
              {checking ? <Spinner /> : <RefreshCw />}
              {checking ? 'Checking…' : 'Check again'}
            </Button>
            {onSave ? (
              <Button variant="outline" size="sm" onClick={() => setEditing('new')}>
                <Plus />
                Add instance
              </Button>
            ) : null}
          </div>
        }
      >
        {instances.length ? (
          instances.map((instance) => {
            const status = statuses[instance.status]
            const StatusIcon = status.icon
            const label = instanceLabel(instance, instances)
            const retryCheck =
              onRetryCheck &&
              instance.canCheck !== false &&
              ['failed', 'missing', 'signed-out'].includes(instance.status)
            const manageable = !namedProfiles || !!instance.profile
            const updatable =
              onUpdate && instance.update && !instance.update.manualCommand && instance.update.state !== 'updating'
            return (
              <div key={instance.id} data-provider-instance={instance.id} data-provider-status={instance.status}>
                <SettingsRow
                  label={
                    <span className="flex items-start gap-3">
                      <span className="flex size-control-sm shrink-0 items-center justify-center rounded-md bg-muted">
                        <ProviderMark provider={instance.mark} />
                      </span>
                      <span className="flex min-w-0 flex-1 flex-col gap-2">
                        <span className="flex min-w-0 flex-col">
                          <span className="truncate">{label}</span>
                          <span className="truncate font-mono text-xs text-muted-foreground">
                            {instance.command}
                            {instance.configDirectory ? ` · ${instance.configDirectory}` : ''}
                          </span>
                          {instance.reason ? (
                            <span className="mt-0.5 text-xs text-muted-foreground">{instance.reason}</span>
                          ) : null}
                          {instance.catalogStale && instance.catalog.length ? (
                            <span className="mt-0.5 text-xs text-muted-foreground">
                              Last known models (refresh required): {instance.catalog.join(', ')}
                            </span>
                          ) : null}
                        </span>
                        {instance.update ? (
                          <UpdateStatus update={instance.update} provider={instance.mark.name} />
                        ) : null}
                        {instance.manualUpdateCommand && !instance.update?.manualCommand ? (
                          <UpdateCommand provider={instance.mark.name} command={instance.manualUpdateCommand} />
                        ) : null}
                        {updatable || retryCheck ? (
                          <span className="flex flex-wrap gap-2">
                            {retryCheck ? (
                              <Button
                                variant="outline"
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
                      </span>
                    </span>
                  }
                >
                  <span className="flex shrink-0 items-center gap-3 self-start">
                    <span className="flex min-h-control-sm items-center gap-1.5 text-xs text-foreground">
                      {instance.status === 'checking' ? (
                        <Spinner className="size-3.5" />
                      ) : (
                        <StatusIcon className={cn('size-3.5', status.className)} />
                      )}
                      {status.label}
                      {instance.version ? (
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
            description="Look for new versions of installed providers. You choose when to install them."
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
          onSave={(value) => onSave(editing === 'new' ? undefined : editing, value)}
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
            <DialogTitle>{editing ? 'Edit provider instance' : 'Add provider instance'}</DialogTitle>
            <DialogDescription>
              A named provider command and configuration. Credentials stay with the provider.
            </DialogDescription>
          </DialogHeader>
          <Field label="Name">
            <Input
              aria-label="Instance name"
              autoFocus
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
              <option>Claude</option>
            </NativeSelect>
          </Field>
          <Field label={namedProfile ? 'Executable path' : 'Command'}>
            <Input
              aria-label={namedProfile ? 'Provider executable path' : 'Provider command'}
              placeholder={namedProfile ? 'Find an installed executable' : undefined}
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
              placeholder={namedProfile ? 'Existing absolute directory' : 'Provider default'}
              onChange={(event) => setInput({ ...input, configDirectory: event.target.value })}
            />
          </Field>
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
                saving || !input.name.trim() || !(namedProfile ? input.configDirectory.trim() : input.command.trim())
              }
            >
              {saving ? 'Saving…' : 'Save instance'}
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
          <Spinner className="size-3.5" />
        ) : update.state === 'failed' ? (
          <CircleAlert className="size-3.5 text-destructive" />
        ) : update.state === 'outdated' ? (
          <TriangleAlert className="size-3.5 text-status-warning-text" />
        ) : (
          <CircleArrowUp className="size-3.5" />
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
      <div className="surface-inset flex min-w-0 items-center gap-1 py-0.5 pr-0.5 pl-3">
        <code className="min-w-0 flex-1 py-1 font-mono wrap-anywhere text-foreground">{command}</code>
        <CopyButton text={command} label={`Copy the ${provider} update command`} />
      </div>
    </div>
  )
}
