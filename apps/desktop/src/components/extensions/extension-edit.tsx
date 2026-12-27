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
import { ResourceIcon } from './extension-artwork'
import type { Assignment, InstalledExtension, NativeTarget } from './extension-view'

export type Edit =
  | { item: InstalledExtension; enabled: boolean }
  | { item: InstalledExtension; rule: Assignment; enabled: boolean | null }
export function targetName(target: NativeTarget) {
  return [target.project?.name ?? 'Profile defaults', target.harnesses.map((p) => p.name).join(', ')].join(' · ')
}

export function ExtensionEdit({
  edit,
  close,
  done,
  refresh,
  reloading = false
}: {
  edit: Edit
  close: () => void
  done: (message: string) => void
  refresh: () => void
  reloading?: boolean
}) {
  const existing = edit.item
  const rule = 'rule' in edit ? edit.rule : undefined
  const [pending, wait] = useState(false)
  const busy = useRef(false)
  const [error, fail] = useState('')
  const target = rule?.target ?? existing.target
  const valid = !!rule || !!existing.setEnabled
  const save = async () => {
    if (!valid || busy.current || reloading) return
    busy.current = true
    wait(true)
    try {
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
            <ResourceIcon item={existing} />
            {(edit.enabled === null
              ? 'Remove preference for '
              : rule?.rejection
                ? 'Block '
                : edit.enabled
                  ? 'Enable '
                  : 'Disable ') +
              existing.name +
              '?'}
          </DialogTitle>
          <DialogDescription>{targetName(target)}</DialogDescription>
        </DialogHeader>
        <div className="surface-inset space-y-2 p-3 text-row">
          <p className="break-words font-medium">{target.source}</p>
          {rule &&
            existing.kind === 'Skill' &&
            (rule.target.skillRule?.byName ? (
              <p>Applies to every Skill named {existing.nativeName} in this profile, in all projects.</p>
            ) : (
              <p>
                Matches only {existing.target.source}/{existing.name}/SKILL.md
                {existing.target.project ? ' in ' + existing.target.project.name : ''}. The full path stays in this
                profile.
              </p>
            ))}
          <p>
            {target.project
              ? target.source.endsWith('settings.local.json')
                ? 'Applies to Claude Code profiles in this project. Other projects keep their settings.'
                : 'Applies to this project and the CLI. Git can share this file with other people.'
              : 'Applies across this profile’s projects and CLI. Project settings can override it.'}
          </p>
          <p className="text-muted-foreground">
            {edit.enabled === null
              ? 'This removes only the selected preference. Other rules may enable access.'
              : edit.enabled
                ? 'Only enable a source you trust. It can run code or access a remote service. Open sessions keep their current setup.'
                : 'Open sessions may still have access until the harness restarts.'}
          </p>
          <p className="text-muted-foreground">
            {isWindowsPlatform
              ? 'Existing files keep their Windows access permissions.'
              : 'The saved file is readable and writable by your account only.'}
          </p>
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
            {pending ? 'Saving…' : 'Apply change'}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
