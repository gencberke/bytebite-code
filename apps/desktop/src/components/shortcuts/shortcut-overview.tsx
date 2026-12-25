import { useRef } from 'react'
import { Dialog, DialogContent, DialogTitle } from '@/components/ui/dialog'
import { Kbd } from '@/components/ui/kbd'
import { composerKeys, shortcutKeys, shortcuts, shortcutSections } from '@/lib/shortcuts'

const sections = (dashboardAvailable: boolean) => [
  ...shortcutSections.map(({ title, ids }) => ({
    title,
    rows: ids
      .filter((id) => dashboardAvailable || id !== 'dashboard')
      .map((id) => ({ title: shortcuts[id].title, keys: shortcutKeys(id) }))
  })),
  { title: 'Message box', rows: composerKeys }
]

/** Every shortcut in one place, by what it acts on. ⌘/ opens it. */
export function ShortcutOverview({
  onClose,
  dashboardAvailable = true
}: {
  onClose: () => void
  dashboardAvailable?: boolean
}) {
  const opener = useRef<HTMLElement | null>(null)
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent
        aria-describedby={undefined}
        className="max-h-[calc(100%-4rem)] overflow-y-auto sm:max-w-2xl"
        // There is nothing to act on, so the list itself takes focus instead of its Close button.
        onCloseAutoFocus={(event) => {
          event.preventDefault()
          const target = opener.current?.isConnected
            ? opener.current
            : (document.querySelector<HTMLElement>('textarea[aria-label="Message"]:not([data-pane-active="false"] *)') ??
              document.querySelector<HTMLElement>('button[aria-label="Archived"]'))
          target?.focus({ preventScroll: true })
        }}
        onOpenAutoFocus={(event) => {
          const active = document.activeElement
          opener.current = active instanceof HTMLElement && active !== document.body ? active : null
          event.preventDefault()
          if (event.currentTarget instanceof HTMLElement) event.currentTarget.focus()
        }}
      >
        <DialogTitle>Keyboard shortcuts</DialogTitle>
        <div className="gap-8 sm:columns-2">
          {sections(dashboardAvailable).map((section) => (
            <section key={section.title} aria-label={section.title} className="mb-6 break-inside-avoid">
              <h3 className="pb-1 text-xs font-medium text-muted-foreground">{section.title}</h3>
              <dl>
                {section.rows.map((row) => (
                  <div key={row.title} className="flex min-h-control-md items-center justify-between gap-4 text-row">
                    <dt className="min-w-0">{row.title}</dt>
                    <dd className="flex shrink-0 items-center gap-0.5">
                      {row.keys.map((key, index) => (
                        <Kbd key={index}>{key}</Kbd>
                      ))}
                    </dd>
                  </div>
                ))}
              </dl>
            </section>
          ))}
        </div>
      </DialogContent>
    </Dialog>
  )
}
