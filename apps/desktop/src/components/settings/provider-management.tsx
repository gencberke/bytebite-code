import { useState } from 'react'
import { CircleAlert, CircleCheck, Plus, RefreshCw } from 'lucide-react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { Button } from '@/components/ui/button'
import { Field } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Spinner } from '@/components/ui/spinner'
import { cn } from '@/lib/class-names'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
  DialogFooter
} from '@/components/ui/dialog'
import { SettingsGroup } from './settings-rows'
import type { ProviderEntryInput, ProviderEntryView } from './provider-management-view'

const labels = {
  unchecked: 'Not checked',
  checking: 'Checking…',
  ready: 'Ready',
  missing: 'Not found',
  'signed-out': 'Not signed in',
  incompatible: 'Incompatible version',
  untested: 'Untested version',
  failed: 'Check failed'
}
const empty: ProviderEntryInput = { provider: 'Codex', name: '', command: 'codex', configDirectory: '' }

type Props = {
  instances: ProviderEntryView[]
  onSave?(id: string | undefined, value: ProviderEntryInput): Promise<string | undefined>
  onRemove?(id: string): Promise<string | undefined>
  onCheck(id: string): void
  onAcknowledge(id: string, version: string): void
}
/** Pending J01 instance management; the existing read-only provider fixtures remain intact. */
export function ProviderManagement({ instances, onSave, onRemove, onCheck, onAcknowledge }: Props) {
  const [editing, setEditing] = useState<ProviderEntryView | 'new'>()
  const [removing, setRemoving] = useState<ProviderEntryView>()
  const [removeError, setRemoveError] = useState<string>()
  return (
    <>
      <SettingsGroup
        title="Providers"
        description="Availability is checked automatically. Install and sign in through the provider."
        action={
          onSave ? (
            <Button variant="outline" size="sm" onClick={() => setEditing('new')}>
              <Plus />
              Add instance
            </Button>
          ) : undefined
        }
      >
        {instances.length ? (
          instances.map((instance) => (
            <div
              key={instance.id}
              data-provider-instance={instance.id}
              data-provider-status={instance.status}
              // The mark has its own column, so everything about the instance starts at one edge.
              className="flex gap-2.5 px-4 py-3"
            >
              <span className="flex size-control-sm shrink-0 items-center justify-center rounded-md bg-muted">
                <ProviderMark provider={instance.mark} />
              </span>
              <div className="flex min-w-0 flex-1 flex-col gap-2">
              <div className="flex min-h-control-sm flex-wrap items-center gap-2.5">
                <span className="min-w-0 flex-1 text-sm font-medium">
                  {instance.provider} · {instance.name}
                </span>
                <span className="flex items-center gap-1.5 text-xs">
                  {instance.status === 'checking' ? (
                    <Spinner className="size-3.5" />
                  ) : instance.status === 'ready' ? (
                    <CircleCheck className="size-3.5 text-status-success" />
                  ) : (
                    <CircleAlert className="size-3.5 text-status-warning" />
                  )}
                  {labels[instance.status]}
                  {instance.version ? (
                    <span className="text-muted-foreground tabular-nums">{instance.version}</span>
                  ) : null}
                </span>
              </div>
              <div className="space-y-1 text-xs text-muted-foreground">
                <p className="break-all font-mono">
                  {instance.command}
                  {instance.configDirectory ? ` · ${instance.configDirectory}` : ''}
                </p>
                {instance.reason ? <p className="text-foreground">{instance.reason}</p> : null}
                {instance.catalog.length ? (
                  <p>
                    {instance.catalogStale ? 'Last known models (refresh required)' : 'Models'}:{' '}
                    {instance.catalog.join(', ')}
                  </p>
                ) : null}
                <p>{instance.capabilities}</p>
              </div>
              <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                {instance.status === 'untested' && instance.version ? (
                  instance.acknowledged ? (
                    <span className="text-xs text-muted-foreground">Version acknowledged for this app run</span>
                  ) : (
                    <Button variant="secondary" size="xs" onClick={() => onAcknowledge(instance.id, instance.version!)}>
                      Use this version
                    </Button>
                  )
                ) : null}
                {/* Quiet actions hang into the gutter by their own padding, so their text meets the edge. */}
                <div
                  className={cn(
                    'flex flex-wrap items-center gap-1',
                    !(instance.status === 'untested' && instance.version) && '-ml-1.5'
                  )}
                >
                <Button
                  variant="ghost"
                  size="xs"
                  disabled={instance.status === 'checking'}
                  onClick={() => onCheck(instance.id)}
                >
                  <RefreshCw />
                  Check again
                </Button>
                {onSave ? (
                  <Button variant="ghost" size="xs" onClick={() => setEditing(instance)}>
                    Edit
                  </Button>
                ) : null}
                {onRemove ? (
                  <Button
                    variant="ghost"
                    size="xs"
                    onClick={() => {
                      setRemoveError(undefined)
                      setRemoving(instance)
                    }}
                  >
                    Remove
                  </Button>
                ) : null}
                </div>
              </div>
              </div>
            </div>
          ))
        ) : (
          <p className="px-4 py-4 text-sm text-muted-foreground">
            Add a provider instance to start new work. Saved sessions remain available.
          </p>
        )}
      </SettingsGroup>
      {editing && onSave ? (
        <ProviderInstanceEditor
          key={editing === 'new' ? 'new' : editing.id}
          value={editing === 'new' ? empty : editing}
          identityLocked={editing !== 'new' && editing.identityLocked}
          editing={editing !== 'new'}
          onClose={() => setEditing(undefined)}
          onSave={(value) => onSave(editing === 'new' ? undefined : editing.id, value)}
        />
      ) : null}
      <Dialog
        open={!!removing}
        onOpenChange={(open) => {
          if (!open) setRemoving(undefined)
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Remove provider instance?</DialogTitle>
            <DialogDescription>
              {removing ? `${removing.provider} · ${removing.name}. ` : ''}Saved history stays available. Sessions using
              this instance will be unable to continue.
            </DialogDescription>
          </DialogHeader>
          {removeError ? (
            <p role="alert" className="text-sm text-destructive">
              {removeError}
            </p>
          ) : null}
          <DialogFooter>
            <Button variant="ghost" onClick={() => setRemoving(undefined)}>
              Cancel
            </Button>
            <Button
              variant="destructive"
              onClick={async () => {
                if (!removing || !onRemove) return
                const error = await onRemove(removing.id)
                if (error) setRemoveError(error)
                else setRemoving(undefined)
              }}
            >
              Remove instance
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  )
}

export function ProviderInstanceEditor({
  value,
  editing = false,
  identityLocked = false,
  onSave,
  onClose
}: {
  value: ProviderEntryInput
  editing?: boolean
  identityLocked?: boolean
  onSave(value: ProviderEntryInput): Promise<string | undefined>
  onClose(): void
}) {
  const [input, setInput] = useState(value)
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
        <form
          onSubmit={async (event) => {
            event.preventDefault()
            if (saving) return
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
                setInput({ ...input, provider, command: provider === 'Codex' ? 'codex' : 'claude' })
              }}
            >
              <option>Codex</option>
              <option>Claude</option>
            </NativeSelect>
          </Field>
          <Field label="Command">
            <Input
              aria-label="Provider command"
              disabled={identityLocked}
              value={input.command}
              onChange={(event) => setInput({ ...input, command: event.target.value })}
            />
          </Field>
          <Field label="Configuration directory">
            <Input
              aria-label="Configuration directory"
              disabled={identityLocked}
              value={input.configDirectory}
              placeholder="Provider default"
              onChange={(event) => setInput({ ...input, configDirectory: event.target.value })}
            />
          </Field>
          {identityLocked ? (
            <p className="text-xs text-muted-foreground">
              Sessions use this instance. Create a new instance to change its provider, command or configuration.
            </p>
          ) : null}
          {error ? (
            <p role="alert" className="text-sm text-destructive">
              {error}
            </p>
          ) : null}
          <DialogFooter>
            <Button type="button" variant="ghost" disabled={saving} onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" disabled={saving || !input.name.trim() || !input.command.trim()}>
              {saving ? 'Saving…' : 'Save instance'}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
