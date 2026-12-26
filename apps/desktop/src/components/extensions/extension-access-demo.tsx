// Proposed interaction only. Local state belongs to one design example.
import { useState } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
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
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { FolderIcon, FoldersIcon } from '@/components/ui/icons'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { SelectButton } from '@/components/ui/select-button'
import {
  folders,
  profiles,
  projectReview,
  reviewSkill,
  type ExtensionSample,
  type Profile,
  type Rule
} from './extension-samples'

export const all = 'Profile defaults'
export function ProjectChoice({ project, onChoose }: { project: string; onChoose: (project: string) => void }) {
  const Icon = project === all ? FoldersIcon : FolderIcon
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <SelectButton aria-label={`Project: ${project}`} className="w-44">
          <span className="flex items-center gap-2">
            <Icon className="size-4 shrink-0 text-muted-foreground" />
            <span className="truncate">{project}</span>
          </span>
        </SelectButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="min-w-48">
        <DropdownMenuLabel>Access for</DropdownMenuLabel>
        <DropdownMenuRadioGroup value={project} onValueChange={onChoose}>
          {[all, ...folders].map((folder) => (
            <DropdownMenuRadioItem value={folder} key={folder}>
              {folder}
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

export function ProfileLabel({ profile }: { profile: (typeof profiles)[number] }) {
  return (
    <span className="inline-flex min-w-0 items-center gap-2">
      <ProviderMark provider={profile} iconClassName="size-4" />
      <span aria-hidden="true" className="truncate">
        {profile.name}
      </span>
    </span>
  )
}

export function ProfileChoice({
  profile,
  choose
}: {
  profile: (typeof profiles)[number]
  choose: (profile: (typeof profiles)[number]) => void
}) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <SelectButton aria-label={'Harness: ' + profile.name} className="w-40">
          <ProfileLabel profile={profile} />
        </SelectButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="min-w-44">
        <DropdownMenuLabel>Harness</DropdownMenuLabel>
        <DropdownMenuRadioGroup
          value={profile.mark}
          onValueChange={(id) => choose(profiles.find((p) => p.mark === id)!)}
        >
          {profiles.map((p) => (
            <DropdownMenuRadioItem value={p.mark} key={p.mark}>
              <ProfileLabel profile={p} />
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

type Assignment = { item: ExtensionSample; profile: (typeof profiles)[number] }
const key = ({ item, profile }: Assignment, project: string) => [item.name, profile.mark, project].join('/')

export function useAccessDemo() {
  const [project, setProject] = useState('ledger-api')
  const [profile, setProfile] = useState(profiles[0]!)
  const [rules, setRules] = useState<Record<string, Rule>>({})
  const [change, setChange] = useState<Assignment & { next: Rule }>()
  const [notice, setNotice] = useState('')
  const global = project === all
  function read(target: Assignment, folder = project) {
    const global = folder === all
    const {
      item,
      profile: { mark }
    } = target
    const base = item.projectOnly ? item.defaults[mark] : (rules[key(target, all)] ?? item.defaults[mark])
    const rule = global
      ? base
      : (rules[key(target, folder)] ??
        (folder === 'ledger-api' ? item.ledger?.[mark] : undefined) ??
        (item.projectOnly ? base : 'Default'))
    const enabled = (rule === 'Default' ? base : rule) === 'On'
    const original =
      !global && folder === 'ledger-api' ? (item.ledger?.[mark] ?? item.defaults[mark]) : item.defaults[mark]
    return { base, rule, enabled, pendingReload: !global && enabled !== (original === 'On') }
  }
  function otherCopy(target: Assignment, folder = project) {
    if (folder !== 'ledger-api' || target.profile.mark !== 'codex') return
    const item = target.item === reviewSkill ? projectReview : target.item === projectReview ? reviewSkill : undefined
    if (item && read({ ...target, item }, folder).enabled)
      return item === reviewSkill ? 'User copy on' : 'Project copy on'
  }
  const apply = () => {
    if (!change) return
    setRules({ ...rules, [key(change, project)]: change.next })
    setNotice(
      `${change.item.name} · ${change.profile.name} · ${project} · ${change.next === 'Default' ? 'Using default' : change.next}. Applies to new sessions.`
    )
    setChange(undefined)
  }
  const choose = (folder: string) => {
    setProject(folder)
    setNotice('')
  }
  return {
    project,
    profile,
    chooseProfile: (next: typeof profile) => {
      setProfile(next)
      setNotice('')
    },
    install: (target: Assignment, folder: string) => {
      const isCustom = target.item.source.startsWith('https://')
      setRules({ ...rules, [key(target, folder)]: isCustom ? 'Off' : 'On' })
      setProfile(target.profile)
      setProject(folder)
      setNotice(
        target.item.name +
          ' installed for ' +
          target.profile.name +
          ' · ' +
          folder +
          (isCustom ? '. Access is off until you enable it.' : '. Available in new sessions.')
      )
    },
    choose,
    read,
    otherCopy,
    setChange,
    notice,
    clearNotice: () => setNotice(''),
    global,
    confirmation: change && (
      <Dialog
        open
        onOpenChange={(open) => {
          if (!open) setChange(undefined)
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              {change.next === 'Default' ? 'Use the default for' : change.next === 'On' ? 'Turn on' : 'Turn off'}{' '}
              {change.item.name}?
            </DialogTitle>
            <DialogDescription>
              {change.profile.name} · {project}
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-2 text-row">
            <p>
              {global
                ? 'Projects without their own rule will follow this default.'
                : change.item.projectOnly
                  ? 'Only the copy in ledger-api will change.'
                  : change.next === 'Default'
                    ? `Remove the project rule. The current default is ${read(change).base?.toLowerCase()}.`
                    : `Override the default for ${project} only.`}
            </p>
            {change.item.source.startsWith('https://') && change.next === 'On' && (
              <p className="break-all">Only enable sources you have reviewed. {change.item.source}</p>
            )}
            {otherCopy(change) && (
              <p className="font-medium">{otherCopy(change)} · This separate Skill will remain available.</p>
            )}
            <p className="text-muted-foreground">
              This changes the harness configuration, including its CLI. Open sessions keep their current access until
              reloaded.
            </p>
          </div>
          <DialogFooter>
            <DialogClose asChild>
              <Button variant="outline">Cancel</Button>
            </DialogClose>
            <Button onClick={apply}>Apply to {global ? 'defaults' : project}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    )
  }
}

export type AccessDemo = ReturnType<typeof useAccessDemo>

export function AccessChoice({ item, profile, access }: Assignment & { access: AccessDemo }) {
  const { base, rule } = access.read({ item, profile })
  if (!base) {
    const reason = item.projectOnly
      ? 'This profile does not discover the project folder.'
      : 'This installation has no compatible version for ' + profile.name + '.'
    return (
      <Tooltip>
        <TooltipTrigger asChild>
          <Button
            variant="ghost"
            size="xs"
            aria-disabled="true"
            aria-label={item.name + ' · ' + profile.name + ' · Unavailable. ' + reason}
            className="font-normal text-muted-foreground"
          >
            Unavailable
          </Button>
        </TooltipTrigger>
        <TooltipContent>{reason}</TooltipContent>
      </Tooltip>
    )
  }
  const inherited = rule === 'Default'
  const label = inherited ? `Default · ${base}` : rule
  const name = `${item.name} · ${profile.name} · ${access.project}`
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <SelectButton aria-label={name + ' · ' + label} className="w-36">
          {label}
        </SelectButton>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="min-w-48">
        <DropdownMenuLabel>
          {profile.name} · {access.project}
        </DropdownMenuLabel>
        <DropdownMenuRadioGroup
          value={rule}
          onValueChange={(value) => {
            if (value !== rule) access.setChange({ item, profile, next: value as Rule })
          }}
        >
          {!access.global && !item.projectOnly ? (
            <DropdownMenuRadioItem value="Default">Use default · {base}</DropdownMenuRadioItem>
          ) : null}
          <DropdownMenuRadioItem value="On">
            {access.global ? 'On by default' : 'On for this project'}
          </DropdownMenuRadioItem>
          <DropdownMenuRadioItem value="Off">
            {access.global ? 'Off by default' : 'Off for this project'}
          </DropdownMenuRadioItem>
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

export function providerName(mark: Profile) {
  return profiles.find((profile) => profile.mark === mark)?.name
}
