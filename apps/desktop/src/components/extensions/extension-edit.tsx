import { isWindowsPlatform } from '@/lib/desktop-platform'
import { useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { SelectButton } from '@/components/ui/select-button'
import { Input } from '@/components/ui/input'
import { ResourceIcon } from './extension-artwork'
import type { Assignment, InstalledExtension, NativeTarget } from './extension-view'
import type { ServerListing } from './server-directory'

export type Edit =
  | { item: InstalledExtension; enabled: boolean }
  | { item: InstalledExtension; rule: Assignment; enabled: boolean | null }
  | { server?: ServerListing }
export function targetName(target: NativeTarget) {
  return [target.project?.name ?? 'Profile defaults', target.harnesses.map((p) => p.name).join(', ')].join(' · ')
}

function validName(name: string) {
  return /^[a-zA-Z0-9_-]{1,40}$/.test(name) && !/^(?:bytebite-code|codex_apps)$/i.test(name) && !name.includes('--bb-')
}

function validUrl(value: string) {
  if (
    new TextEncoder().encode(value).length > 2048 ||
    !value.startsWith('https://') ||
    /[\s\\{}$?#\p{Cc}]/u.test(value)
  )
    return false
  try {
    const url = new URL(value)
    return !!url.host && !url.username && !url.password
  } catch {
    return false
  }
}

export function ExtensionEdit({
  edit,
  targets,
  close,
  done,
  refresh,
  reloading = false
}: {
  edit: Edit
  targets: NativeTarget[]
  close: () => void
  done: (message: string) => void
  refresh: () => void
  reloading?: boolean
}) {
  const existing = 'item' in edit ? edit.item : undefined
  const rule = 'rule' in edit ? edit.rule : undefined
  const server = 'server' in edit ? edit.server : undefined
  const [id, choose] = useState('')
  const [name, rename] = useState(server?.id ?? '')
  const [url, update] = useState(server?.source ?? '')
  const [pending, wait] = useState(false)
  const busy = useRef(false)
  const [error, fail] = useState('')
  const target = rule?.target ?? existing?.target ?? targets.find((t) => t.id === id)
  const valid =
    !!target && (existing ? !!rule || !!existing.setEnabled : !!target.add && validName(name) && validUrl(url))
  const save = async () => {
    if (!target || !valid || busy.current || reloading) return
    busy.current = true
    wait(true)
    try {
      if ('item' in edit) {
        if ('rule' in edit) {
          await edit.rule.apply(edit.enabled)
          done('Preference saved. Restart the harness to load changes.')
          return
        }
        await edit.item.setEnabled!(edit.enabled)
        done(
          targetName(target) +
            ' · ' +
            edit.item.name +
            (edit.enabled ? ' is on' : ' is off') +
            '. Restart the harness to load changes.'
        )
      } else {
        await target.add!(name, url)
        done(
          targetName(target) +
            ' · ' +
            name +
            (target.approval ? ' added. Claude handles access.' : ' added with access off.')
        )
      }
    } catch (e) {
      fail(e instanceof Error ? e.message : String(e))
      refresh()
      wait(false)
      busy.current = false
    }
  }
  return (
    <Dialog
      open
      onOpenChange={(v) => {
        if (!v && !pending) close()
      }}
    >
      <DialogContent className="max-h-11/12 overflow-y-auto" showCloseButton={!pending}>
        <DialogHeader>
          <DialogTitle className="flex items-center gap-3">
            {(server || existing) && <ResourceIcon item={(server ?? existing)!} />}
            {'item' in edit
              ? (edit.enabled === null
                  ? 'Remove preference for '
                  : rule?.rejection
                    ? 'Block '
                    : edit.enabled
                      ? 'Enable '
                      : 'Disable ') +
                edit.item.name +
                '?'
              : server
                ? 'Add ' + server.name
                : 'Add MCP server'}
          </DialogTitle>
          <DialogDescription>
            {existing && target ? targetName(target) : 'Choose where to save this HTTPS server.'}
          </DialogDescription>
        </DialogHeader>
        {!existing && (
          <>
            <label className="space-y-1 text-row">
              Server name
              <Input
                value={name}
                maxLength={40}
                placeholder="project-docs"
                disabled={pending}
                onChange={(e) => rename(e.currentTarget.value)}
              />
            </label>
            {name && !validName(name) && (
              <p className="text-row text-destructive">
                Use an unreserved name with letters, numbers, hyphens or underscores.
              </p>
            )}
            <label className="space-y-1 text-row">
              Server URL
              <Input
                readOnly={!!server}
                disabled={pending}
                value={url}
                maxLength={2048}
                placeholder="https://example.com/mcp"
                onChange={(e) => update(e.currentTarget.value)}
              />
            </label>
            {url && !validUrl(url) && (
              <p className="text-row text-destructive">Use HTTPS without credentials, query parameters or fragments.</p>
            )}
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <SelectButton
                  disabled={pending}
                  aria-label={target ? 'Configuration target: ' + targetName(target) : 'Configuration target'}
                  className="w-full"
                >
                  {target ? targetName(target) : 'Choose a project or profile'}
                </SelectButton>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="start" className="max-w-96">
                <DropdownMenuRadioGroup value={id} onValueChange={choose}>
                  {targets.map((t) => (
                    <DropdownMenuRadioItem key={t.id} value={t.id}>
                      {targetName(t)}
                    </DropdownMenuRadioItem>
                  ))}
                </DropdownMenuRadioGroup>
              </DropdownMenuContent>
            </DropdownMenu>
          </>
        )}
        <div className="surface-inset space-y-2 p-3 text-row">
          {target && (
            <>
              <p className="break-words font-medium">{target.source}</p>
              {rule && existing?.kind === 'Skill' && (
                <p>
                  Matches only {existing.target.source}/{existing.name}/SKILL.md
                  {existing.target.project ? ' in ' + existing.target.project.name : ''}. The full path stays in this
                  profile.
                </p>
              )}
              <p>
                {target.project
                  ? target.source.endsWith('settings.local.json')
                    ? 'Applies to Claude Code profiles in this project. Other projects keep their settings.'
                    : 'Applies to this project and the CLI. Git can share this file with other people.'
                  : 'Applies across this profile’s projects and CLI. Project settings can override it.'}
              </p>
            </>
          )}
          <p className="text-muted-foreground">
            {'item' in edit
              ? edit.enabled === null
                ? 'This removes only the selected preference. Other rules may enable access.'
                : edit.enabled
                  ? 'Only enable a source you trust. It can run code or access a remote service. Open sessions keep their current setup.'
                  : 'Open sessions may still have access until the harness restarts.'
              : target?.approval
                ? 'Claude handles approval. If all project servers are approved, it may connect immediately. Keep secrets out of the URL.'
                : 'Starts disabled with a unique server ID. Keep secrets out of the URL.'}
          </p>
          {target && (
            <p className="text-muted-foreground">
              {isWindowsPlatform
                ? 'Existing files keep their Windows access permissions.'
                : 'The saved file is readable and writable by your account only.'}
            </p>
          )}
        </div>
        {error && (
          <p role="alert" className="text-destructive text-row">
            {error}
          </p>
        )}
        <DialogFooter>
          <Button variant="outline" disabled={pending} onClick={close}>
            Cancel
          </Button>
          <Button disabled={!valid || pending || reloading} onClick={() => void save()}>
            {pending ? 'Saving…' : existing ? 'Apply change' : target?.approval ? 'Add to project' : 'Add disabled'}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
