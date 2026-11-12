import { ArrowDown } from 'lucide-react'

/** A pill that returns the reader to the end of the timeline. */
export function JumpToLatest({ onJump }: { onJump: () => void }) {
  return (
    <button
      type="button"
      onClick={onJump}
      className="flex h-8 items-center gap-1.5 rounded-full border bg-popover px-3 text-xs text-popover-foreground shadow-floating outline-none hover:bg-accent focus-visible:ring-[3px] focus-visible:ring-ring/50"
    >
      <ArrowDown className="size-3.5" />
      Jump to latest
    </button>
  )
}
