import { FolderPlus, MessageSquarePlus } from 'lucide-react'
import { ShortcutList } from '@/components/shortcuts/shortcut-list'
import { Button } from '@/components/ui/button'

type LandingProps = {
  onNewSession: () => void
  onAddProject: () => void
}

/** The center pane when no session is open: the one thing to do next, then the shortcuts. */
export function Landing({ onNewSession, onAddProject }: LandingProps) {
  return (
    <div data-slot="landing" className="flex flex-1 items-center justify-center px-6">
      <div className="flex w-full max-w-sm flex-col items-center gap-5 text-center">
        <span className="flex size-11 items-center justify-center rounded-xl border bg-card text-chat-foreground shadow-xs">
          <MessageSquarePlus className="size-5" />
        </span>
        <div className="flex flex-col gap-1">
          <h1 className="text-title text-chat-foreground-strong">No session open</h1>
          <p className="text-sm text-chat-foreground-faint">Open a session from the sidebar, or start a new one.</p>
        </div>
        <div className="flex gap-2">
          <Button onClick={onNewSession}>
            <MessageSquarePlus />
            New session
          </Button>
          <Button variant="outline" onClick={onAddProject}>
            <FolderPlus />
            Add project
          </Button>
        </div>
        <div className="mt-2 w-full max-w-64 border-t pt-5">
          <ShortcutList
            ids={[
              'new-session',
              'search-sessions',
              'toggle-sidebar',
              'toggle-changes',
              'toggle-plan-mode',
              'open-settings'
            ]}
          />
        </div>
      </div>
    </div>
  )
}
