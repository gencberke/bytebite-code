import { X } from 'lucide-react'
import { useEffect, useRef, type KeyboardEvent, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/class-names'

type RequestCardFrameProps = {
  label: string
  icon?: ReactNode
  title: ReactNode
  onCancel?: () => void
  onKeyDown?: (event: KeyboardEvent<HTMLElement>) => void
  busy?: boolean
  className?: string
  children: ReactNode
}

/**
 * The shared shell of every Request card: one look for every provider, never restyled
 * (STYLEGUIDE, Components). It takes focus when it appears so Esc cancels right away;
 * focus lands on the card, not on an option, so Enter cannot approve by accident.
 */
export function RequestCardFrame({
  label,
  icon,
  title,
  onCancel,
  onKeyDown,
  busy,
  className,
  children
}: RequestCardFrameProps) {
  const ref = useRef<HTMLElement>(null)

  useEffect(() => {
    ref.current?.focus({ preventScroll: true })
  }, [])

  // The chosen option is disabled while the answer is sent; keep focus on the card, not the page.
  useEffect(() => {
    const active = document.activeElement
    const lost = !ref.current?.contains(active) || (active instanceof HTMLButtonElement && active.disabled)
    if (busy && lost) ref.current?.focus({ preventScroll: true })
  }, [busy])

  const handleKeyDown = (event: KeyboardEvent<HTMLElement>) => {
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
      aria-busy={busy || undefined}
      onKeyDown={handleKeyDown}
      data-slot="request-card"
      className={cn(
        'flex flex-col rounded-lg border border-input bg-card text-card-foreground shadow-xs outline-none',
        'focus-visible:ring-2 focus-visible:ring-ring',
        className
      )}
    >
      <header className="flex items-start gap-2 px-4 pt-3">
        {icon && (
          <span className="mt-0.5 flex size-4 shrink-0 items-center justify-center text-muted-foreground">{icon}</span>
        )}
        <h3 className="line-clamp-2 min-w-0 flex-1 text-sm font-semibold">{title}</h3>
        {onCancel && (
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label="Cancel request"
            onClick={onCancel}
            disabled={busy}
            className="-mt-0.5 -mr-1.5 text-muted-foreground"
          >
            <X />
          </Button>
        )}
      </header>
      {children}
    </section>
  )
}
