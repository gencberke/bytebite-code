import { useEffect, useRef, useState, type ComponentProps } from 'react'
import type { Element } from 'hast'
import { cn } from '@/lib/class-names'
import { ChatTableActions } from './chat-table-actions'

/** A header cell: the strong step over the rule that ends the header. */
const headerCell =
  // ui-check-ignore font-weight: an author's Markdown emphasis
  'border-b border-chat-code-border px-3 py-2 text-left font-semibold whitespace-nowrap text-chat-foreground-strong first:pl-0 last:pr-0'

/** A body cell: one rule under each row but the last; the value stays on one line. */
const bodyCell = 'border-b border-chat-code-border px-3 py-2 whitespace-nowrap first:pl-0 last:pr-0'

export function CanvasTableHeaderCell(props: ComponentProps<'th'>) {
  return <th className={headerCell} {...props} />
}

export function CanvasTableCell(props: ComponentProps<'td'>) {
  return <td className={bodyCell} {...props} />
}

/**
 * A Markdown table on the chat canvas, with no well (D-62): a rule under the header and one under
 * each row but the last, the first column on the reply's edge. A value never breaks inside its
 * cell ("1,702 ms" stays whole), so a table wider than the column scrolls sideways inside the
 * reply. Then the scroll area takes keyboard focus as a named region, and an edge that hides
 * columns fades, as the side panel's tab strip does, so a cut column reads as more to reach.
 */
export function CanvasTable({
  node,
  enhance,
  ...props
}: ComponentProps<'table'> & { node?: Element; enhance?: boolean }) {
  const area = useRef<HTMLDivElement>(null)
  const [hidden, setHidden] = useState({ start: false, end: false })
  useEffect(() => {
    const element = area.current
    if (!element || typeof ResizeObserver === 'undefined') return
    const measure = () => {
      const start = element.scrollLeft > 1
      const end = element.scrollLeft + element.clientWidth < element.scrollWidth - 1
      setHidden((previous) => (previous.start === start && previous.end === end ? previous : { start, end }))
    }
    measure()
    element.addEventListener('scroll', measure, { passive: true })
    // The table grows while a reply streams; the column changes with the window.
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    if (element.firstElementChild) observer.observe(element.firstElementChild)
    return () => {
      element.removeEventListener('scroll', measure)
      observer.disconnect()
    }
  }, [])
  const scrolls = hidden.start || hidden.end
  return (
    <div data-slot="canvas-table" className="group/table my-4 focus-ring-inset has-[>:focus-visible]:outline-ring">
      {enhance && node && <ChatTableActions node={node}>{props.children}</ChatTableActions>}
      <div
        ref={area}
        {...(scrolls ? { tabIndex: 0, role: 'region', 'aria-label': 'Scrollable table' } : {})}
        className={cn(
          // ui-check-ignore bare-outline-none: the non-masked wrapper draws the inset ring
          'overflow-x-auto outline-none',
          hidden.start && 'mask-l-from-90%',
          hidden.end && 'mask-r-from-90%'
        )}
      >
        <table className="w-full border-collapse tabular-nums [&_tr:last-child>td]:border-b-0" {...props} />
      </div>
    </div>
  )
}
