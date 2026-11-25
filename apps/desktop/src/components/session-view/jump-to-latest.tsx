import { ArrowDownIcon } from '@/components/ui/icons'
import { Button } from '@/components/ui/button'

/** A pill that returns the reader to the end of the timeline. */
export function JumpToLatest({ onJump }: { onJump: () => void }) {
  return (
    <Button
      variant="secondary"
      size="sm"
      onClick={onJump}
      // It floats over the conversation, so its fills are opaque and it takes the floating elevation.
      // ui-check-ignore box: a floating surface keeps its edge over the content scrolling under it
      className="rounded-full border bg-popover text-xs text-popover-foreground shadow-floating hover:bg-secondary has-[>svg]:pr-3"
    >
      <ArrowDownIcon />
      Jump to latest
    </Button>
  )
}
