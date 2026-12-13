import { ArrowRotateCwIcon, ChevronDownUpIcon } from '@/components/ui/icons'
import { IconButton } from '@/components/ui/icon-button'
import { PendingIcon } from '@/components/ui/pending-icon'

export function FilesActions({
  refreshing,
  canCollapse,
  refresh,
  collapse
}: {
  refreshing: boolean
  canCollapse: boolean
  refresh: () => void
  collapse: () => void
}) {
  return (
    <>
      <IconButton
        size="sm"
        label="Refresh files"
        // Busy, not disabled, so keyboard focus stays on the control while it reads.
        aria-busy={refreshing || undefined}
        onClick={() => !refreshing && refresh()}
        className="text-muted-foreground"
      >
        {refreshing ? <PendingIcon /> : <ArrowRotateCwIcon />}
      </IconButton>
      <IconButton
        size="sm"
        label="Collapse all folders"
        disabled={!canCollapse}
        onClick={collapse}
        className="text-muted-foreground"
      >
        <ChevronDownUpIcon />
      </IconButton>
    </>
  )
}

export function FileTabNotice({ message }: { message: string }) {
  return (
    <p role="status" className="px-3 py-2 text-xs text-muted-foreground">
      {message}
    </p>
  )
}
