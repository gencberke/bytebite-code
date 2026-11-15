import { cn } from '@/lib/class-names'
import { shortcutLabel, type ShortcutId } from '@/lib/shortcuts'

/**
 * A shortcut printed after a label, in a tooltip, a menu or a row. It takes the text color
 * around it; the surface it sits on decides how quiet it is (`TooltipHint`, a secondary color).
 */
export function ShortcutHint({ id, className }: { id: ShortcutId; className?: string }) {
  return <kbd className={cn('font-sans tabular-nums', className)}>{shortcutLabel(id)}</kbd>
}
