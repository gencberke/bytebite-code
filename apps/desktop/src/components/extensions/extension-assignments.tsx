import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger
} from '@/components/ui/dropdown-menu'
import { SelectButton } from '@/components/ui/select-button'
import { targetName, type Edit } from './extension-edit'
import type { Assignment, InstalledExtension } from './extension-view'

function accessSummary(item: InstalledExtension, rule: Assignment, miss?: string) {
  const project = rule.target.project
  if (rule.rejection)
    return rule.setting === false
      ? 'Blocked in this project. Other projects keep their settings.'
      : 'Claude handles approval. You can block this server for this project.'
  if (project) {
    const enabled = rule.setting ?? item.enabled
    if (enabled === undefined) return project.name + ' follows the profile setting.'
    return (
      (enabled ? 'On in ' : 'Off in ') +
      project.name +
      (rule.setting === undefined ? ' by default.' : '. This project overrides the profile default.')
    )
  }
  const names = rule.target.harnesses.map((p) => p.name).join(', ')
  const reach = rule.target.skillRule?.byName ? 'every Skill named ' + item.nativeName : 'this exact Skill file'
  if (rule.setting === false) return 'Off for ' + names + '. This preference applies to ' + reach + '.'
  return miss ?? 'Set a preference for ' + reach + '. The harness decides when to use it.'
}

export function ExtensionAssignments({
  item,
  assignments,
  focused,
  miss,
  change
}: {
  item: InstalledExtension
  assignments: Assignment[]
  focused?: boolean
  miss?: string
  change: (edit: Edit) => void
}) {
  const skill = item.kind === 'Skill'
  const rejection = assignments[0]?.rejection
  const options = rejection
    ? [
        { key: 'default', name: 'Use Claude rules', enabled: null },
        { key: 'off', name: 'Block', enabled: false }
      ]
    : [
        { key: 'default', name: skill ? 'Use harness rules' : 'Use profile setting', enabled: null },
        { key: 'on', name: 'On', enabled: true },
        { key: 'off', name: 'Off', enabled: false }
      ]
  return (
    <section className="space-y-3">
      <h2 className="font-medium text-reading">{skill ? 'Access by profile' : 'Project access'}</h2>
      <p className={focused ? 'text-secondary-foreground' : 'text-muted-foreground'}>
        {(focused || rejection) && assignments[0]
          ? accessSummary(item, assignments[0], miss)
          : skill
            ? 'Codex settings cover this exact file. Claude Code and OpenCode settings cover every Skill with this name.'
            : 'Project settings apply to all profiles of this harness using the project. Other projects keep their settings.'}
      </p>
      {assignments.map((rule) => {
        const current = options.find((o) => o.enabled === (rule.setting ?? null))!
        const label = targetName(rule.target)
        const sharedPlugin = item.kind === 'Plugin' && rule.target.harnesses.length > 1
        return (
          <div
            key={rule.target.id}
            className="flex flex-wrap items-center justify-between gap-2 border-b pb-3 last:border-b-0"
          >
            <span className="break-words">{label}</span>
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <SelectButton aria-label={label + ': ' + current.name}>{current.name}</SelectButton>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuRadioGroup
                  value={current.key}
                  onValueChange={(key) => {
                    const option = options.find((o) => o.key === key)
                    if (option && option !== current) change({ item, rule, enabled: option.enabled })
                  }}
                >
                  {options.map((o) => (
                    <DropdownMenuRadioItem key={o.key} value={o.key} disabled={sharedPlugin && o.enabled === true}>
                      {sharedPlugin && o.enabled === true ? 'On · Check each profile first' : o.name}
                    </DropdownMenuRadioItem>
                  ))}
                </DropdownMenuRadioGroup>
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        )
      })}
    </section>
  )
}
