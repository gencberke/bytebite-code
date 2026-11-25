import { ExclamationMarkCircleIcon, WarningIcon } from '@/components/ui/icons'
import { useState, type ReactNode } from 'react'
import { cn } from '@/lib/class-names'
import { DisclosureRow } from './disclosure-row'
import type { NoticeTone, TonedNoticeView } from './timeline-view'

/** A one-line, faint notice between Items, such as a model switch (answer 4). */
export function PlainNotice({ icon, children }: { icon?: ReactNode; children: ReactNode }) {
  return (
    <p data-slot="plain-notice" className="flex min-h-control-sm items-center gap-1 px-1 text-sm text-chat-foreground-faint">
      {icon ? <span className="flex size-4 shrink-0 items-center justify-center [&_svg]:size-3.5">{icon}</span> : null}
      <span className="min-w-0 flex-1">{children}</span>
    </p>
  )
}

const tone: Record<NoticeTone, { icon: typeof ExclamationMarkCircleIcon; box: string; iconClass: string; role: 'status' | 'alert' }> = {
  // A warning sits in a well; an error keeps an attention edge.
  warning: { icon: WarningIcon, box: 'surface-inset', iconClass: 'text-chat-warning', role: 'status' },
  // ui-check-ignore box: an error is attention, so it keeps its edge
  error: { icon: ExclamationMarkCircleIcon, box: 'rounded-lg border border-destructive/30 bg-destructive/5', iconClass: 'text-destructive', role: 'alert' }
}

/**
 * A notice the user must read or act on: an error, an interrupted turn. Actions sit under the
 * text; raw provider output waits behind "Details".
 */
export function TonedNotice({ notice, actions }: { notice: TonedNoticeView; actions?: ReactNode }) {
  const [detailsOpen, setDetailsOpen] = useState(false)
  const style = tone[notice.tone]
  const Icon = style.icon

  return (
    <section data-slot="toned-notice" role={style.role} className={cn('flex gap-3 p-3 text-sm text-chat-foreground', style.box)}>
      <Icon aria-hidden="true" className={cn('mt-0.5 size-4 shrink-0', style.iconClass)} />
      <div className="flex min-w-0 flex-1 flex-col gap-2">
        <div className="flex flex-col gap-0.5">
          <p className="font-medium text-chat-foreground-strong">{notice.title}</p>
          {notice.body ? <p className="text-chat-foreground-faint">{notice.body}</p> : null}
        </div>
        {actions ? <div className="flex flex-wrap gap-2">{actions}</div> : null}
        {notice.details ? (
          <div className="-mx-1 flex flex-col gap-1">
            <DisclosureRow expanded={detailsOpen} onToggle={() => setDetailsOpen(!detailsOpen)} className="text-xs">
              Details
            </DisclosureRow>
            {detailsOpen ? (
              <pre className="surface-inset mx-1 max-h-40 overflow-auto px-3 py-2 font-mono text-chat-code whitespace-pre-wrap text-chat-code-foreground">
                {notice.details}
              </pre>
            ) : null}
          </div>
        ) : null}
      </div>
    </section>
  )
}
