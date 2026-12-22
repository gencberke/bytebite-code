import { useState } from 'react'
import { createPortal } from 'react-dom'
import Markdown from 'react-markdown'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogTitle, DialogTrigger } from '@/components/ui/dialog'
import { IconButton } from '@/components/ui/icon-button'
import { XIcon } from '@/components/ui/icons'
import type { AppUpdateView } from './status-bar-view'

type NotesView = Pick<AppUpdateView, 'version' | 'history' | 'latest' | 'notes'>

function ReleaseBody({ notes }: { notes: string }) {
  if (!notes.trim()) return <p className="text-muted-foreground">No notes for this version.</p>
  return (
    <div className="space-y-2 text-muted-foreground wrap-anywhere [&_li+li]:mt-2 [&_ul]:list-disc [&_ul]:pl-4">
      <Markdown
        skipHtml
        unwrapDisallowed
        allowedElements={['h2', 'h3', 'p', 'ul', 'li', 'strong', 'em', 'code']}
        components={{
          h2: ({ children }) => <h3 className="font-medium text-foreground">{children}</h3>,
          h3: ({ children }) => <h3 className="mt-4 font-medium text-foreground first:mt-0">{children}</h3>
        }}
      >
        {notes}
      </Markdown>
    </div>
  )
}

export function WhatsNew({
  app,
  preview,
  label = "What's New?",
  defaultOpen,
  onClose
}: {
  app: NotesView
  preview?: boolean
  label?: string
  defaultOpen?: boolean
  onClose?: () => void
}) {
  // Keep the version being read stable through the next automatic check.
  const [reading, setReading] = useState(app)
  const { version, history, latest, notes } = reading
  const entries = [...history]
  if (entries[0]?.version !== version) entries.unshift({ version, notes: '' })
  if (latest) entries.splice(preview ? 0 : 1, 0, { version: latest, notes: notes ?? '' })
  return (
    <Dialog defaultOpen={defaultOpen} onOpenChange={(open) => (open ? setReading(app) : onClose?.())}>
      <DialogTrigger asChild>
        <Button size="sm" variant={preview || onClose ? 'link' : 'outline'}>
          {label}
        </Button>
      </DialogTrigger>
      <DialogContent aria-describedby={undefined} className="min-w-0 grid-cols-1">
        <DialogTitle>What's New?</DialogTitle>
        <div className="max-h-[calc(100dvh-10rem)] overflow-y-auto text-sm">
          {entries.map((entry) => (
            <details
              key={entry.version}
              className="border-t py-3 first:border-t-0 first:pt-0 last:pb-0"
              open={entry.version === (preview && latest ? latest : version)}
            >
              <summary className="focus-ring-inset cursor-pointer rounded-md px-2 py-1 font-medium tabular-nums">
                {entry.version}
                <span className="ml-2 text-xs font-normal text-muted-foreground">
                  {entry.version === latest ? 'Available' : entry.version === version ? 'Installed' : ''}
                </span>
              </summary>
              <div className="px-2 py-3">
                <ReleaseBody notes={entry.notes} />
              </div>
            </details>
          ))}
        </div>
      </DialogContent>
    </Dialog>
  )
}

export function UpgradeNotice({ app }: { app: AppUpdateView }) {
  return createPortal(
    <div
      role="status"
      className="fixed bottom-12 left-3 z-50 flex max-w-[calc(100%-1.5rem)] flex-wrap items-center gap-1 surface-floating p-2 pl-3 text-xs"
    >
      Updated to {app.version}
      <WhatsNew app={app} onClose={app.dismissUpgrade} />
      <IconButton label="Dismiss update notice" size="xs" onClick={app.dismissUpgrade}>
        <XIcon />
      </IconButton>
    </div>,
    document.body
  )
}
