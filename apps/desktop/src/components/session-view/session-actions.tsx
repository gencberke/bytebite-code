import { useEffect, useRef, useState, type ReactNode, type Ref } from 'react'
import { cn } from '@/lib/class-names'
import { DotsHorizontalIcon, ChatsIcon, BranchAltIcon, SidebarFloatingRightIcon } from '@/components/ui/icons'
import { IconButton } from '@/components/ui/icon-button'

type SessionActionsProps = {
  /** A phone: one button opens the actions, and the title keeps its room. */
  compact?: boolean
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
  compact,
  inspector,
  sideRequest,
  tools,
  sidePanelOpen,
  sidePanelToggleRef,
  onSidePanelOpenChange,
  onFork
}: SessionActionsProps) {
  const [open, setOpen] = useState(false)
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!open) return
    const close = (event: PointerEvent) => {
      if (!(event.target instanceof Node) || !box.current?.contains(event.target)) setOpen(false)
    }
    document.addEventListener('pointerdown', close)
    return () => document.removeEventListener('pointerdown', close)
  }, [open])
  // The dialogs behind these buttons belong to them, so they stay mounted while hidden.
  const actions = (
    <>
      {onFork ? (
        <IconButton label="Fork session" onClick={onFork}>
          <BranchAltIcon />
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
    </>
  )
  return (
    <div
      ref={box}
      data-slot="session-actions"
      className="relative flex items-center gap-0.5 text-muted-foreground"
      onKeyDown={(event) => {
        if (event.key !== 'Escape' || !open) return
        event.stopPropagation()
        setOpen(false)
      }}
    >
      {sideRequest ? (
        <IconButton label="Side chat needs your answer" onClick={sideRequest}>
          <ChatsIcon className="text-primary" />
        </IconButton>
      ) : null}
      {compact ? (
        <>
          <IconButton label="Session actions" aria-expanded={open} onClick={() => setOpen(!open)}>
            <DotsHorizontalIcon />
          </IconButton>
          <div
            className={cn(
              'absolute top-full right-0 z-10 gap-1 rounded-lg bg-popover p-1 shadow-floating',
              open ? 'flex' : 'hidden'
            )}
          >
            {actions}
          </div>
        </>
      ) : (
        actions
      )}
    </div>
  )
}
