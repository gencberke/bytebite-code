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
          className={cn(
            'flex h-control-xs max-w-full min-w-0 items-center gap-1 rounded-md bg-accent pl-1.5 text-xs text-accent-foreground',
            onRemove ? 'pr-0.5' : 'pr-1.5'
          )}
        >
          <ToolsSkillsIcon className="size-3 shrink-0 text-muted-foreground" aria-hidden="true" />
          <span className="min-w-0 truncate">{skill.label}</span>
          {onRemove ? (
            <IconButton
              size="2xs"
              side="top"
              label={`Remove ${skill.label}`}
              tooltip="Remove"
              // Keep focus in the draft; the composer returns it there after removing.
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => onRemove(skill.id)}
              // The mark stays small; a transparent edge grows its hit area to the control-xs step.
              className="relative shrink-0 text-muted-foreground before:absolute before:top-1/2 before:left-1/2 before:size-control-xs before:-translate-1/2 hover:text-foreground"
            >
              <XIcon className="size-3" />
            </IconButton>
          ) : null}
        </li>
      ))}
    </ul>
  )
}
