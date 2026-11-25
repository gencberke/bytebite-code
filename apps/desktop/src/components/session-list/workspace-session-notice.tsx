import { FolderIcon } from '@/components/ui/icons'
import type { WorkspaceSessionView } from './workspace-session-view'
/** A quiet workspace/title status, shared by managed and adopted Sessions. */
export function WorkspaceSessionNotice({ workspace, titleState }: WorkspaceSessionView) {
  return (
    <div data-slot="workspace-session" className="space-y-1 text-xs text-chat-foreground-faint">
      <p className="flex items-center gap-1.5">
        <FolderIcon className="size-3 shrink-0" />
        <span className="truncate" title={workspace}>
          {workspace}
        </span>
      </p>
      {titleState === 'pending' ? (
        <p>Generating a title…</p>
      ) : titleState === 'fallback' ? (
        <p>Title model unavailable. Using your first message.</p>
      ) : null}
    </div>
  )
}
