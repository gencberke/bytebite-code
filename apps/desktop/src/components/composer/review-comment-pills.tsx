import { useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { IconButton } from '@/components/ui/icon-button'
import { Popover, PopoverTrigger } from '@/components/ui/popover'
import { QuoteEditor, type QuoteView } from './quote-editor'
import { ChatIcon, FollowupIcon, XIcon } from '@/components/ui/icons'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import type { DiffCommentView } from '../changes-panel/changes-view'

export function ReviewCommentPills({
  comments,
  editQuote,
  remove
}: {
  comments: (DiffCommentView | QuoteView)[]
  editQuote?: (entry: QuoteView, comment: string) => boolean
  remove?: (index: number) => void
}) {
  const [editing, setEditing] = useState<QuoteView>()
  const [preview, setPreview] = useState<DiffCommentView | QuoteView>()
  const trigger = useRef<HTMLButtonElement>(null)
  if (editing && (!editQuote || !comments.includes(editing))) setEditing(undefined)
  if (preview && !comments.includes(preview)) setPreview(undefined)
  if (!comments.length) return null
  return (
    <>
      <ul aria-label="Review comments" className="flex max-h-32 flex-wrap gap-1.5 overflow-auto px-1 pt-1.5">
        {comments.map((entry, index) => {
          if ('quote' in entry) {
            const number = index + 1
            const text = entry.comment || entry.quote
            const excerpt = text.length > 80 ? text.slice(0, 80) + '…' : text
            const pill = (
              <Button
                size="xs"
                variant="ghost"
                onClick={
                  editQuote
                    ? undefined
                    : (event) => {
                        trigger.current = event.currentTarget
                        setPreview(entry)
                      }
                }
                aria-label={`${editQuote ? 'Edit' : 'Preview'} quote ${number}: ${excerpt}`}
                className="h-auto min-w-0 shrink gap-2 py-1 text-left"
              >
                <FollowupIcon className="text-muted-foreground" />
                <span className="flex min-w-0 max-w-64 flex-col">
                  <span className="truncate font-normal text-muted-foreground">{entry.quote}</span>
                  {entry.comment && <span className="truncate">{entry.comment}</span>}
                </span>
              </Button>
            )
            return (
              <li
                key={index}
                className="flex max-w-full min-w-0 items-center rounded-md bg-accent pr-1 text-accent-foreground"
              >
                {editQuote ? (
                  <Popover modal open={editing === entry} onOpenChange={(open) => setEditing(open ? entry : undefined)}>
                    <PopoverTrigger asChild>{pill}</PopoverTrigger>
                    {editing === entry && (
                      <QuoteEditor
                        quote={entry.quote}
                        initial={entry.comment}
                        save={(comment) => editQuote(entry, comment)}
                        close={() => setEditing(undefined)}
                      />
                    )}
                  </Popover>
                ) : (
                  pill
                )}
                {remove && (
                  <IconButton
                    size="2xs"
                    label={'Remove quote ' + number}
                    tooltip="Remove quote"
                    onClick={() => remove(index)}
                  >
                    <XIcon />
                  </IconButton>
                )}
              </li>
            )
          }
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
                : document.querySelector<HTMLTextAreaElement>(
                    'textarea[aria-label="Message"]:not([data-pane-active="false"] *)'
                  )
              target?.focus({ preventScroll: true })
            }}
          >
            <DialogHeader>
              <DialogTitle>{'quote' in preview ? 'Reply quote' : 'Review comment'}</DialogTitle>
              <DialogDescription className="break-all">
                {'quote' in preview ? 'Quoted passage' : preview.path + ' · ' + preview.layer + ' · ' + preview.label}
              </DialogDescription>
            </DialogHeader>
            {preview.comment && (
              <p className="max-h-40 overflow-auto text-row whitespace-pre-wrap break-words">{preview.comment}</p>
            )}
            <pre className="surface-inset max-h-56 overflow-auto p-3 font-mono text-xs whitespace-pre-wrap break-all">
              {'quote' in preview ? preview.quote : preview.diff}
            </pre>
          </DialogContent>
        </Dialog>
      )}
    </>
  )
}
