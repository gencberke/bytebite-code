import { RemoteSessionContext } from '@/components/remote/session-context'
import { XIcon } from '@/components/ui/icons'
import { useContext, useEffect, useId, useRef, type KeyboardEvent, type ReactNode } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { cn } from '@/lib/class-names'

export function useCanRespond() {
  const remote = useContext(RemoteSessionContext)
  return !remote || (remote.peer.online && remote.peer.scopes.includes('respond'))
}

type RequestCardFrameProps = {
  label: string
  icon?: ReactNode
  title: ReactNode
  onCancel?: () => void
  onKeyDown?: (event: KeyboardEvent<HTMLElement>) => void
  busy?: boolean
  /** Changes when the card shows other content, such as another question, that may disable the focused control. */
  view?: unknown
  className?: string
  children: ReactNode
}

/**
 * The shared shell of every Request card: one look for every provider, never restyled
 * (STYLEGUIDE, Components). It takes focus when it appears so Esc cancels right away;
 * focus lands on the card, not on an option, so Enter cannot approve by accident. A card in the
 * inactive pane of a split never takes focus, which would also move the user to that pane.
 */
export function RequestCardFrame({
  label,
  icon,
  title,
  onCancel,
  onKeyDown,
  busy,
  view,
  className,
  children
}: RequestCardFrameProps) {
  const ref = useRef<HTMLElement>(null)
  const titleId = useId()
  const takeFocus = () => {
    const card = ref.current
    if (card && !card.closest('[data-pane-active="false"]')) card.focus({ preventScroll: true })
  }

  useEffect(() => {
    if (!document.activeElement?.closest('[data-slot="session-find"], [data-slot="dialog-content"]')) takeFocus()
  }, [])

  // The chosen option is disabled while the answer is sent; keep focus on the card, not the page.
  useEffect(() => {
    const active = document.activeElement
    const lost = !ref.current?.contains(active) || (active instanceof HTMLButtonElement && active.disabled)
    if (busy && lost && !active?.closest('[data-slot="session-find"], [data-slot="dialog-content"]')) takeFocus()
  }, [busy])

  // Other content can disable or remove the focused control; the card then takes focus back,
  // but never from somewhere else the user moved it.
  useEffect(() => {
    const active = document.activeElement
    const lost =
      !active ||
      active === document.body ||
      (ref.current?.contains(active) && active instanceof HTMLButtonElement && active.disabled)
    if (lost) takeFocus()
  }, [view])

  const handleKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.nativeEvent.isComposing) return
    if (event.key === 'Escape' && onCancel && !busy) {
      event.preventDefault()
      onCancel()
      return
    }
    onKeyDown?.(event)
  }

  return (
    <section
      ref={ref}
      tabIndex={-1}
      aria-label={label}
      aria-describedby={titleId}
      aria-busy={busy || undefined}
      onKeyDown={handleKeyDown}
      data-slot="request-card"
      className={cn(
        // The one surface that waits on the user: its edge and icon carry the agent-question
        // color. Focused as a whole, it keeps that edge, firmer, inside the field halo.
        // ui-check-ignore focus-recipe: the edge stays the request's own color under focus-field
        'surface-card focus-field flex flex-col border-agent-question/50 focus-visible:border-agent-question',
        className
      )}
    >
      <header className="flex items-start gap-2 px-4 pt-4">
        {icon && (
          <span className="mt-0.5 flex size-4 shrink-0 items-center justify-center text-agent-question">{icon}</span>
        )}
        <h3 id={titleId} className="min-w-0 flex-1 text-sm font-medium whitespace-pre-wrap wrap-anywhere">
          {title}
        </h3>
        {onCancel && (
          <IconButton
            size="xs"
            side="top"
            label="Cancel request"
            onClick={onCancel}
            disabled={busy}
            className="-mt-0.5 -mr-1.5 text-muted-foreground"
          >
            <XIcon />
          </IconButton>
        )}
      </header>
      {children}
    </section>
  )
}
