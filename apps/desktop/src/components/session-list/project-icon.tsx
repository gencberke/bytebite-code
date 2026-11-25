import { FolderIcon, FolderOpenIcon } from '@/components/ui/icons'
import { cn } from '@/lib/class-names'

/**
 * A Project's mark: a monochrome folder, open while its group shows its Sessions (after Codex,
 * owner 2026-11-23). It takes the surrounding text color; callers quiet it where it sits beside
 * the name.
 */
export function ProjectIcon({ open = false, className }: { open?: boolean; className?: string }) {
  const Icon = open ? FolderOpenIcon : FolderIcon
  return <Icon data-slot="project-icon" aria-hidden="true" className={cn('size-4 shrink-0', className)} />
}
