import { FolderClosed } from 'lucide-react'

/** The workspace of the saved Session. Its location is a fact and has no picker. */
export function ComposerLocation({ workspace, projectName }: { workspace: string; projectName?: string }) {
  const label = projectName ?? (workspace.split(/[\\/]/).filter(Boolean).at(-1) || workspace)
  return (
    <span
      title={workspace}
      className="flex h-control-md min-w-0 max-w-full items-center gap-1.5 px-3 text-row text-chat-foreground-faint"
    >
      <FolderClosed className="size-4 shrink-0" aria-hidden="true" />
      <span className="truncate">{label}</span>
    </span>
  )
}
