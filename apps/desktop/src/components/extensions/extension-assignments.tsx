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

export function ExtensionAssignments({
  item,
  assignments,
  change
}: {
  item: InstalledExtension
  assignments: Assignment[]
  change: (edit: Edit) => void
}) {
  const skill = item.kind === 'Skill'
  const options = [
    { key: 'default', name: skill ? 'Use harness rules' : 'Use profile setting', enabled: null },
    { key: 'on', name: 'On', enabled: true },
    { key: 'off', name: 'Off', enabled: false }
  ]
  return (
    <section className="space-y-3">
      <h2 className="font-medium text-reading">{skill ? 'Access by profile' : 'Project access'}</h2>
      <p className="text-muted-foreground">
        {skill
          ? 'Set a preference for this exact Skill file. The harness decides when to use it.'
          : 'Each project setting applies to all Codex profiles using that project. Other projects keep their settings.'}
      </p>
      {assignments.map((rule) => {
        const current = options.find((o) => o.enabled === (rule.setting ?? null))!
        const label = targetName(rule.target)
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
                    <DropdownMenuRadioItem key={o.key} value={o.key}>
                      {o.name}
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
