import { cn } from '@/lib/class-names'
import { shortcutLabel, type ShortcutId } from '@/lib/shortcuts'

/** A shortcut printed after a label, in a tooltip, a menu or a row. It inherits the text color and dims it. */
export function ShortcutHint({ id, className }: { id: ShortcutId; className?: string }) {
  return <kbd className={cn('font-sans tracking-wide tabular-nums opacity-60', className)}>{shortcutLabel(id)}</kbd>
}
