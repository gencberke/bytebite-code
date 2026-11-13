import { Package, X } from 'lucide-react'
import type { SkillPillView } from './composer-view'

/** Skills chosen from the `/` menu, at the start of the draft. */
export function SkillPills({ skills, onRemove }: { skills: SkillPillView[]; onRemove?: (id: string) => void }) {
  if (skills.length === 0) return null
  return (
    <ul className="flex flex-wrap gap-1.5 px-2 pt-1.5" aria-label="Skills">
      {skills.map((skill) => (
        <li
          key={skill.id}
          className="flex h-6 items-center gap-1 rounded-md border bg-accent pr-0.5 pl-1.5 text-xs text-accent-foreground"
        >
          <Package className="size-3 text-muted-foreground" aria-hidden="true" />
          {skill.label}
          {onRemove ? (
            <button
              type="button"
              aria-label={`Remove ${skill.label}`}
              onClick={() => onRemove(skill.id)}
              className="flex size-5 items-center justify-center rounded-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50"
            >
              <X className="size-3" />
            </button>
          ) : null}
        </li>
      ))}
    </ul>
  )
}
