import { FolderPlus, MessageSquarePlus } from 'lucide-react'
import { ShortcutList } from '@/components/shortcuts/shortcut-list'
import { Button } from '@/components/ui/button'

type LandingProps = {
  onNewSession: () => void
  onAddProject: () => void
}

/** The center pane when no session is open. */
export function Landing({ onNewSession, onAddProject }: LandingProps) {
  return (
    <div data-slot="landing" className="flex flex-1 items-center justify-center px-6">
      <div className="flex w-full max-w-lg flex-col items-center gap-4 text-center">
        <span className="flex size-12 items-center justify-center rounded-full bg-accent text-accent-foreground">
          <MessageSquarePlus className="size-5" />
        </span>
        <div className="flex flex-col gap-1">
          <p className="text-sm font-medium text-chat-foreground-strong">No session open</p>
          <p className="text-xs text-chat-foreground-faint">Open a session from the sidebar, or start a new one.</p>
        </div>
        <div className="flex gap-2">
          <Button variant="secondary" size="sm" onClick={onNewSession}>
            <MessageSquarePlus />
            New session
          </Button>
          <Button variant="secondary" size="sm" onClick={onAddProject}>
            <FolderPlus />
            Add project
          </Button>
        </div>
        <div className="mt-4 w-full max-w-64">
          <ShortcutList ids={['new-session', 'search-sessions', 'toggle-sidebar', 'toggle-changes', 'toggle-plan-mode', 'open-settings']} />
        </div>
      </div>
    </div>
  )
}
