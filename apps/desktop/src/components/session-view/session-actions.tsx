import type { ReactNode, Ref } from 'react'
import { ChatsIcon, BranchAltIcon, SidebarFloatingRightIcon } from '@/components/ui/icons'
import { IconButton } from '@/components/ui/icon-button'

type SessionActionsProps = {
  sideRequest?: () => void
  tools?: ReactNode
  inspector?: ReactNode
  sidePanelOpen?: boolean
  sidePanelToggleRef?: Ref<HTMLButtonElement>
  /** Absent while the side panel has no tool to show. */
  onSidePanelOpenChange?: (open: boolean) => void
  /** Absent when the provider instance cannot fork. */
  onFork?: () => void
}

/**
 * The session's actions on the right of the titlebar. The session view has no title:
 * the sidebar row and tab name the Session.
 */
export function SessionActions({
  inspector,
  sideRequest,
  tools,
  sidePanelOpen,
  sidePanelToggleRef,
  onSidePanelOpenChange,
  onFork
}: SessionActionsProps) {
  return (
    <div data-slot="session-actions" className="flex items-center gap-0.5 text-muted-foreground">
      {onFork ? (
        <IconButton label="Fork session" onClick={onFork}>
          <BranchAltIcon />
        </IconButton>
      ) : null}
      {sideRequest ? (
        <IconButton label="Side chat needs your answer" onClick={sideRequest}>
          <ChatsIcon className="text-primary" />
        </IconButton>
      ) : null}
      {tools}
      {inspector}
      {onSidePanelOpenChange ? (
        <IconButton
          label={sidePanelOpen ? 'Hide side panel' : 'Show side panel'}
          ref={sidePanelToggleRef}
          aria-pressed={sidePanelOpen}
          onClick={() => onSidePanelOpenChange(!sidePanelOpen)}
        >
          <SidebarFloatingRightIcon />
        </IconButton>
      ) : null}
    </div>
  )
}
