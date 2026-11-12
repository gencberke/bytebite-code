/** "+12 −3" with the diff colors. A zero side is left out. */
export function ChangeCounts({ additions, deletions }: { additions: number; deletions: number }) {
  return (
    <span className="flex shrink-0 items-center gap-1 text-xs tabular-nums">
      {additions > 0 && <span className="text-chat-diff-added">+{additions}</span>}
      {deletions > 0 && <span className="text-chat-diff-removed">−{deletions}</span>}
      <span className="sr-only">
        {additions} added, {deletions} removed
      </span>
    </span>
  )
}
