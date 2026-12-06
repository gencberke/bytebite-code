import { ToolsSkillsIcon, XIcon } from '@/components/ui/icons'
import { IconButton } from '@/components/ui/icon-button'
import { cn } from '@/lib/class-names'
import type { SkillPillView } from './composer-view'

/**
 * Skills chosen from the `/` menu: at the start of the draft, removable; read-only on a queued or
 * sent message.
 */
export function SkillPills({
  skills,
  onRemove,
  className
}: {
  skills: SkillPillView[]
  onRemove?: (id: string) => void
  className?: string
}) {
  if (skills.length === 0) return null
  return (
    <ul className={cn('flex flex-wrap gap-1.5 px-1 pt-1.5', className)} aria-label="Skills">
      {skills.map((skill) => (
        <li
          key={skill.id}
          className="flex h-control-xs items-center gap-1 rounded-md bg-accent pr-0.5 pl-1.5 text-xs text-accent-foreground"
        >
          <ToolsSkillsIcon className="size-3 text-muted-foreground" aria-hidden="true" />
          {skill.label}
          {onRemove ? (
            <IconButton
              size="2xs"
              side="top"
              label={`Remove ${skill.label}`}
              tooltip="Remove"
              onClick={() => onRemove(skill.id)}
              // The mark stays small; a transparent edge grows its hit area to the control-xs step.
              className="relative text-muted-foreground before:absolute before:top-1/2 before:left-1/2 before:size-control-xs before:-translate-1/2 hover:text-foreground"
            >
              <XIcon className="size-3" />
            </IconButton>
          ) : null}
        </li>
      ))}
    </ul>
  )
}
