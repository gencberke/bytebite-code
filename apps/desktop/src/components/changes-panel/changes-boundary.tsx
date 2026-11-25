import { ExclamationMarkCircleIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'
import type { ChangesBoundaryView } from './changes-boundary-view'

export function ChangesBoundary({ view, onReview }: { view: ChangesBoundaryView; onReview?: () => void }) {
  return (
    <div
      data-slot="changes-boundary"
      role={view.failed ? 'status' : undefined}
      className="flex items-start gap-2 px-3 py-2 text-xs text-muted-foreground"
    >
      {view.failed ? <ExclamationMarkCircleIcon className="mt-0.5 size-3.5 shrink-0 text-destructive" /> : null}
      <div className="min-w-0 flex-1 space-y-1">
        <p className="font-medium text-foreground">{view.title}</p>
        <p>{view.detail}</p>
        {onReview ? (
          <Button variant="ghost" size="xs" onClick={onReview}>
            Review changes
          </Button>
        ) : null}
      </div>
    </div>
  )
}
