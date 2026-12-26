// All changes in this preview stay in memory. No credentials or provider calls.
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'
import {
  all,
  ProfileLabel,
  AccessChoice,
  ProfileChoice,
  ProjectChoice,
  providerName,
  type AccessDemo
} from './extension-access-demo'
import type { LibraryFilter } from './extension-library'
import { ResourceIcon } from './extension-artwork'
import { folders, profiles, projectReview, reviewSkill, type ExtensionSample } from './extension-samples'

export function publicSource(value: string) {
  try {
    const url = new URL(value)
    return url.protocol === 'https:' && !url.username && !url.password && !url.search && !url.hash && !!url.host
  } catch {
    return false
  }
}

type Setting = { name: string; description: string; initial: boolean }
function options(item: ExtensionSample): Setting[] {
  if (item.kind === 'Plugin')
    return (item.bundled ?? []).map((name) => ({ name, description: 'Included with ' + item.name, initial: true }))
  if (item.kind === 'Skill')
    return [
      { name: 'Show in the slash menu', description: 'Offer this copy when you type / in a message.', initial: true },
      {
        name: 'Allow automatic use',
        description: 'Let the model choose this Skill without an explicit mention.',
        initial: false
      }
    ]
  if (item.name === 'Linear')
    return [
      { name: 'Read issues', description: 'Find issues, comments and project updates.', initial: true },
      { name: 'Create issues', description: 'Open new issues in your Linear workspace.', initial: false },
      { name: 'Edit issues', description: 'Change status, priority or assignee.', initial: false }
    ]
  return [
    { name: 'List resources', description: 'Let sessions discover resources on this server.', initial: true },
    {
      name: 'Allow tools',
      description: 'Expose server tools to the harness. Approval rules still apply.',
      initial: false
    }
  ]
}

type SettingChange = { key: string; name: string; value: string | boolean }
export function Configuration({
  item,
  access,
  scope: filter,
  installed,
  install,
  updated,
  review,
  values,
  save
}: {
  item: ExtensionSample
  scope: LibraryFilter
  access: AccessDemo
  installed: boolean
  install: () => void
  updated: boolean
  review: () => void
  values: Record<string, string | boolean>
  save: (setting: SettingChange) => void
}) {
  const [chooseTarget, showTargets] = useState(installed && (!filter.harness || !filter.project))
  const { project, profile } = access
  const target = { item, profile }
  const { base, pendingReload } = access.read(target)
  const [change, edit] = useState<SettingChange>()
  const scope = [item.name, profile.mark, project].join('/')
  const applied = Object.keys(values).some((key) => key.startsWith(scope + '/'))
  const defaults = [item.name, profile.mark, all].join('/')
  const key = scope + '/endpoint'
  const override = chooseTarget ? undefined : (values[key] ?? values[defaults + '/endpoint'])
  const needsSignIn = item.kind === 'MCP server' && typeof override === 'string'
  const endpoint = needsSignIn ? override : item.name === 'Linear' ? 'https://mcp.linear.app/mcp' : item.source
  const version = !chooseTarget && updated && item.update?.profile === profile.mark ? item.update.next : item.version
  const kind = item.kind
  const local = item === reviewSkill || item === projectReview
  const source = local
    ? item === projectReview
      ? '.agents/skills/code-review'
      : '~/.agents/skills/code-review'
    : item.source
  const other = access.otherCopy(target)
  const canEdit = installed && !chooseTarget && base && (!item.projectOnly || project === 'ledger-api')
  return (
    <div className="space-y-8">
      <div className="space-y-4">
        <div className="flex flex-wrap items-center gap-4">
          <ResourceIcon item={item} size="large" />
          <div className="flex min-w-0 flex-1 basis-48 flex-col gap-1">
            <h1 className="text-title break-words">{item.name}</h1>
            <p className="text-row text-muted-foreground">
              {kind} · {version}
              {needsSignIn || item.source.startsWith('https:') || local ? '' : ' · ' + item.source}
            </p>
          </div>
          {!installed ? (
            <Button onClick={install}>Install</Button>
          ) : !chooseTarget && item.update?.profile === profile.mark && !updated ? (
            <Button variant="outline" onClick={review}>
              Review update · {providerName(item.update.profile)}
            </Button>
          ) : null}
        </div>
        <p className="text-reading text-secondary-foreground">{item.description}</p>
      </div>
      {chooseTarget ? (
        <section className="space-y-3">
          <h2 className="font-medium text-reading">Configure access</h2>
          {profiles
            .filter((p) => (!filter.harness || p.mark === filter.harness) && item.defaults[p.mark])
            .map((p) => (
              <div key={p.mark} className="space-y-3 border-b py-3 last:border-b-0">
                <ProfileLabel profile={p} />
                <div className="flex flex-wrap gap-2">
                  {(item.projectOnly ? ['ledger-api'] : filter.project ? [filter.project] : [...folders, all]).map(
                    (folder) => {
                      const enabled = access.read({ item, profile: p }, folder).enabled
                      return (
                        <Button
                          key={folder}
                          size="sm"
                          variant="outline"
                          className="font-normal"
                          aria-label={p.name + ' · ' + folder + ' · ' + (enabled ? 'On' : 'Off')}
                          onClick={() => {
                            access.choose(folder)
                            access.chooseProfile(p)
                            showTargets(false)
                          }}
                        >
                          {folder}
                          <span className="text-muted-foreground">{enabled ? 'On' : 'Off'}</span>
                        </Button>
                      )
                    }
                  )}
                </div>
              </div>
            ))}
        </section>
      ) : installed ? (
        <section className="space-y-3">
          <h2 className="text-reading font-medium">Access</h2>
          <div className="surface-inset space-y-3 p-4">
            <div className="flex flex-wrap items-center gap-2">
              <ProjectChoice project={project} onChoose={access.choose} />
              <ProfileChoice profile={profile} choose={access.chooseProfile} />
              <div className="flex-1" />
              {canEdit && <AccessChoice item={item} profile={profile} access={access} />}
            </div>
            <p className="text-row text-muted-foreground">
              {item.projectOnly && project !== 'ledger-api'
                ? 'This copy belongs to ledger-api.'
                : !base
                  ? 'This installation is unavailable for ' + profile.name + '.'
                  : access.global
                    ? 'Projects without their own rule use this setting.'
                    : item.projectOnly
                      ? 'Installed in this project folder only.'
                      : 'The ' +
                        profile.name +
                        ' default is ' +
                        base.toLowerCase() +
                        '. Changes here apply only to ' +
                        project +
                        '.'}
              {other && ' The ' + (item === projectReview ? 'user' : 'project') + ' copy is also enabled.'}
            </p>
          </div>
          {(pendingReload || applied || (updated && item.update?.profile === profile.mark)) && (
            <p role="status" className="text-row text-status-warning-text">
              Saved for new sessions. Reload open sessions to apply changes.
            </p>
          )}
        </section>
      ) : (
        <section className="space-y-2">
          <h2 className="text-reading font-medium">About this {kind === 'MCP server' ? kind : kind.toLowerCase()}</h2>
          <p className="text-secondary-foreground">
            {item.bundled
              ? 'Includes ' + item.bundled.join(', ') + '.'
              : kind === 'Skill'
                ? 'Adds instructions to the slash menu for your chosen project and harness.'
                : 'Adds a remote connection to your chosen harness. Sign in separately before using it.'}
          </p>
        </section>
      )}
      {canEdit && (
        <>
          {(local || publicSource(String(endpoint))) && (
            <section className="space-y-3">
              <h2 className="text-reading font-medium">
                {local ? 'Skill source' : kind === 'MCP server' ? 'Connection' : 'Source'}
              </h2>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="min-w-0 break-all font-mono text-row text-muted-foreground">
                  {local ? source : String(endpoint)}
                </span>
                {kind === 'MCP server' && (
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => edit({ name: 'Server URL', key, value: endpoint })}
                  >
                    Edit URL
                  </Button>
                )}
              </div>
              {needsSignIn && (
                <p className="text-xs text-status-warning-text">
                  Sign in to the new server before reviewing its tools. Previous grants stay with the original server.
                </p>
              )}
            </section>
          )}
          {!needsSignIn && (
            <section className="space-y-1">
              <h2 className="pb-2 text-reading font-medium">
                {kind === 'MCP server' ? 'Tool access' : kind === 'Plugin' ? 'Included tools' : 'Invocation'}
              </h2>
              {options(item).map((option) => {
                const key = scope + '/' + option.name
                const value = values[key] ?? values[defaults + '/' + option.name] ?? option.initial
                return (
                  <div
                    className="flex items-center justify-between gap-4 border-b py-3 last:border-b-0"
                    key={option.name}
                  >
                    <div className="space-y-1">
                      <p className="font-medium">{option.name}</p>
                      <p className="text-muted-foreground">{option.description}</p>
                    </div>
                    <Switch
                      aria-label={option.name}
                      checked={!!value}
                      onCheckedChange={(on) => edit({ key, name: option.name, value: on })}
                    />
                  </div>
                )
              })}
            </section>
          )}
        </>
      )}
      {change && (
        <Dialog
          open
          onOpenChange={(open) => {
            if (!open) edit(undefined)
          }}
        >
          <DialogContent>
            <DialogHeader>
              <DialogTitle>
                {typeof change.value === 'string'
                  ? 'Change server URL'
                  : (change.value ? 'Allow ' : 'Turn off ') + change.name + '?'}
              </DialogTitle>
              <DialogDescription>
                {item.name} · {profile.name} · {project}
              </DialogDescription>
            </DialogHeader>
            {typeof change.value === 'string' ? (
              <label className="space-y-2 text-row">
                {change.name}
                <Input value={change.value} onChange={(e) => edit({ ...change, value: e.target.value })} />
                <span className="text-muted-foreground">
                  Enter an HTTPS URL without credentials or query parameters. The new server will need a separate
                  sign-in.
                </span>
              </label>
            ) : null}
            <p className="text-row">
              {access.global ? 'Applies to projects using the profile default.' : 'Applies only to ' + project + '.'}{' '}
              This also affects the CLI. Existing sessions keep their access until reloaded.
            </p>
            <DialogFooter>
              <DialogClose asChild>
                <Button variant="outline">Cancel</Button>
              </DialogClose>
              <Button
                disabled={
                  typeof change.value === 'string' && (!publicSource(change.value) || change.value === endpoint)
                }
                onClick={() => {
                  save(change)
                  edit(undefined)
                }}
              >
                Save changes
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      )}
    </div>
  )
}
