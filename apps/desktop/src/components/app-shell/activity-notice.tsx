import { Button } from '@/components/ui/button'

/** Under a filtered list: that nothing matches, and how many hidden Sessions wait for the user. */
export function ActivityNotice({ hidden, empty, onClear }: { hidden: number; empty: boolean; onClear: () => void }) {
  if (!hidden && !empty) return null
  return (
    <div
      className="sticky bottom-0 flex items-center justify-between gap-1 bg-sidebar px-2 pt-3 text-xs text-sidebar-secondary-foreground"
      role="status"
    >
      <span>
        {empty && 'No matching sessions. '}
        {hidden > 0 && (hidden === 1 ? '1 hidden session needs you' : hidden + ' hidden sessions need you')}
      </span>
      <Button size="xs" variant="ghost" onClick={onClear}>
        {hidden ? 'Show' : 'Clear filters'}
      </Button>
    </div>
  )
}
