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
import { DropdownMenu, DropdownMenuTrigger, DropdownMenuContent, DropdownMenuItem } from '@/components/ui/dropdown-menu'
import { ChevronDownMdIcon, McpIcon, PluginIcon, ToolsSkillsIcon, PlusIcon } from '@/components/ui/icons'
import { Input } from '@/components/ui/input'
import { ProfileChoice, ProjectChoice, all, type AccessDemo } from './extension-access-demo'
import type { LibraryFilter } from './extension-library'
import { ResourceIcon } from './extension-artwork'
import { publicSource } from './extension-configuration-demo'
import { directory, profiles, type ExtensionSample } from './extension-samples'

type Kind = ExtensionSample['kind']
export type InstallTarget = ExtensionSample | Kind
export function AddMenu({ start }: { start: (item: Kind) => void }) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button className="rounded-full">
          <PlusIcon />
          Add
          <ChevronDownMdIcon />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="min-w-56">
        <DropdownMenuItem onSelect={() => start('MCP server')}>
          <McpIcon />
          Add MCP server
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => start('Plugin')}>
          <PluginIcon />
          Add plugin from Git
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => start('Skill')}>
          <ToolsSkillsIcon />
          Add Skill from Git
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

export function InstallDemo({
  target,
  scope,
  items,
  access,
  finish,
  cancel
}: {
  scope: LibraryFilter
  target: InstallTarget
  items: ExtensionSample[]
  access: AccessDemo
  finish: (item: ExtensionSample, project: string, harness: string) => void
  cancel: () => void
}) {
  const [project, choose] = useState(scope.project || 'ledger-api')
  const [profile, chooseProfile] = useState(profiles.find((p) => p.mark === scope.harness) ?? profiles[0]!)
  const [name, rename] = useState('')
  const [address, edit] = useState('')
  const custom = typeof target === 'string'
  const kind = custom ? target : target.kind
  const remote = kind === 'MCP server'
  const duplicate =
    custom &&
    [...items, ...directory.flatMap((group) => group.items)].some(
      (item) => item.name.toLowerCase() === name.trim().toLowerCase()
    )
  const valid = !custom || (!!name.trim() && !duplicate && publicSource(address))
  const install = () => {
    if (!valid) return
    const item = custom
      ? {
          name: name.trim(),
          kind,
          description: remote ? 'Custom remote connection.' : 'Added from a Git repository.',
          version: remote ? 'Remote' : 'Git',
          source: address,
          defaults: Object.fromEntries(profiles.map((p) => [p.mark, 'Off'])),
          bundled: kind === 'Plugin' ? ['Plugin tools'] : undefined
        }
      : target
    access.install({ item, profile }, project)
    finish(item, project === all ? '' : project, profile.mark)
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) cancel()
      }}
    >
      <DialogContent className="max-h-11/12 overflow-y-auto">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-3">
            {custom ? (
              'Add ' + kind
            ) : (
              <>
                <ResourceIcon item={target} />
                Install {target.name}
              </>
            )}
          </DialogTitle>
          <DialogDescription>
            {custom
              ? 'Preview a new source. Use sample values only.'
              : kind + ' · ' + target.source + ' · ' + target.version}
          </DialogDescription>
        </DialogHeader>
        {custom && (
          <div className="space-y-3 text-row">
            <label className="block space-y-1">
              <span>Name</span>
              <Input
                value={name}
                placeholder={remote ? 'Project docs' : 'Release checks'}
                onChange={(e) => rename(e.target.value)}
                maxLength={48}
              />
            </label>
            {duplicate && (
              <p role="alert" className="text-destructive">
                That name is already in the catalog.
              </p>
            )}
            <label className="block space-y-1">
              <span>{remote ? 'Server URL' : 'Repository URL'}</span>
              <Input
                value={address}
                placeholder={remote ? 'https://docs.example.com/mcp' : 'https://example.com/team/tools.git'}
                onChange={(e) => edit(e.target.value)}
              />
            </label>
            <p className="text-xs text-muted-foreground">Use an HTTPS URL without credentials or query parameters.</p>
          </div>
        )}
        <div className="space-y-2 text-row">
          <p className="font-medium">Install for</p>
          <div className="flex flex-wrap gap-2">
            <ProjectChoice project={project} onChoose={choose} />
            <ProfileChoice profile={profile} choose={chooseProfile} />
          </div>
        </div>
        <div className="surface-inset space-y-2 p-3 text-row">
          <p>
            {custom && !remote
              ? 'Saves the repository source. No commands will run.'
              : remote
                ? 'Adds a remote server. Sign in separately before using tools.'
                : kind === 'Plugin' && !custom
                  ? 'Includes ' + target.bundled?.join(', ') + '.'
                  : 'Adds instructions to the slash menu.'}
          </p>
          <p className="text-muted-foreground">
            {custom
              ? 'Access starts off. Review the source before enabling it.'
              : project === all
                ? 'Enabled for projects that use this default.'
                : 'Enabled only in ' + project + '.'}{' '}
            Includes the {profile.name} CLI. Open sessions keep their current setup.
          </p>
        </div>
        <DialogFooter>
          <DialogClose asChild>
            <Button variant="outline">Cancel</Button>
          </DialogClose>
          <Button onClick={install} disabled={!valid}>
            {custom ? 'Add disabled' : 'Install'}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
