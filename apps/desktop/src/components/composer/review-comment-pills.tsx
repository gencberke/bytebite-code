import { useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { ChatIcon, XIcon } from '@/components/ui/icons'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import type { DiffCommentView } from '../changes-panel/changes-view'

export function ReviewCommentPills({
  comments,
  remove
}: {
  comments: DiffCommentView[]
  remove?: (index: number) => void
}) {
  const [preview, setPreview] = useState<DiffCommentView>()
  const trigger = useRef<HTMLButtonElement>(null)
  if (!comments.length) return null
  return (
    <>
      <ul aria-label="Review comments" className="flex max-h-32 flex-wrap gap-1.5 overflow-auto px-1 pt-1.5">
        {comments.map((entry, index) => {
          const caption = entry.path + ' · ' + entry.layer + ' · ' + entry.label
          return (
            <li
              key={index}
              className="flex h-control-xs max-w-full min-w-0 items-center rounded-md bg-accent text-xs text-accent-foreground"
            >
              <Button
                size="xs"
                variant="ghost"
                aria-label={'Preview comment on ' + caption}
                onClick={(event) => {
                  trigger.current = event.currentTarget
                  setPreview(entry)
                }}
                className="min-w-0 gap-1 px-1.5"
              >
                <ChatIcon className="size-3 shrink-0" />
                <span className="truncate">{entry.path}</span>
                <span className="shrink-0">
                  {entry.layer} · {entry.label}
                </span>
              </Button>
              {remove && (
                <IconButton
                  size="2xs"
                  label={'Remove comment on ' + caption}
                  tooltip="Remove comment"
                  onClick={() => remove(index)}
                >
                  <XIcon />
                </IconButton>
              )}
            </li>
          )
        })}
      </ul>
      {preview && comments.includes(preview) && (
        <Dialog
          open
          onOpenChange={(open) => {
            if (!open) setPreview(undefined)
          }}
        >
          <DialogContent
            className="max-h-[calc(100dvh-2rem)] overflow-y-auto"
            onCloseAutoFocus={(event) => {
              event.preventDefault()
              const target = trigger.current?.isConnected
                ? trigger.current
                : document.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')
              target?.focus({ preventScroll: true })
            }}
          >
            <DialogHeader>
              <DialogTitle>Review comment</DialogTitle>
              <DialogDescription className="break-all">
                {preview.path} · {preview.layer} · {preview.label}
              </DialogDescription>
            </DialogHeader>
            <p className="max-h-40 overflow-auto text-row whitespace-pre-wrap break-words">{preview.comment}</p>
            <pre className="surface-inset max-h-56 overflow-auto p-3 font-mono text-xs whitespace-pre-wrap break-all">
              {preview.diff}
            </pre>
          </DialogContent>
        </Dialog>
      )}
    </>
  )
}
