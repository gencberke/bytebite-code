import { ArrowDown } from 'lucide-react'
import { Button } from '@/components/ui/button'

/** A pill that returns the reader to the end of the timeline. */
export function JumpToLatest({ onJump }: { onJump: () => void }) {
  return (
    <Button
      variant="secondary"
      size="sm"
      onClick={onJump}
      // It floats over the conversation, so its fills are opaque and it takes the floating elevation.
      className="rounded-full border bg-popover text-xs text-popover-foreground shadow-floating hover:bg-secondary has-[>svg]:pr-3"
    >
      <ArrowDown />
      Jump to latest
    </Button>
  )
}
