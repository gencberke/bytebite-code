import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { PopoverContent } from '@/components/ui/popover'
import { hasModKey } from '@/lib/platform-keys'

export type QuoteView = { quote: string; comment: string }

export function QuoteEditor({
  quote,
  initial,
  save,
  close
}: {
  quote: string
  initial?: string
  save: (comment: string) => boolean
  close: () => void
}) {
  const [comment, setComment] = useState(initial ?? '')
  const [failed, setFailed] = useState(false)
  const tooLong = quote.length > 32_000
  const submit = () => {
    if (tooLong) return
    if (save(comment.trim())) close()
    else setFailed(true)
  }
  return (
    <PopoverContent
      side="top"
      align="start"
      aria-label={initial === undefined ? 'Add quote' : 'Edit quote'}
      className="flex max-h-(--radix-popover-content-available-height) w-80 max-w-(--radix-popover-content-available-width) flex-col gap-2 overflow-auto"
      onEscapeKeyDown={(event) => {
        if (event.isComposing) event.preventDefault()
      }}
      onInteractOutside={(event) => {
        if (comment !== (initial ?? '')) event.preventDefault()
      }}
      onCloseAutoFocus={(event) => {
        if (initial !== undefined) return
        event.preventDefault()
        document
          .querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]:not([data-pane-active="false"] *)')
          ?.focus({ preventScroll: true })
      }}
    >
      <blockquote className="max-h-28 shrink-0 overflow-auto border-l-2 pl-2 text-row whitespace-pre-wrap text-muted-foreground break-words">
        {quote}
      </blockquote>
      <textarea
        aria-label="Quote comment"
        placeholder="Add a comment…"
        className="surface-inset focus-ring w-full shrink-0 resize-y px-3 py-2 text-row placeholder:text-muted-foreground"
        rows={3}
        maxLength={16000}
        value={comment}
        onChange={(event) => setComment(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (event.key === 'Enter' && hasModKey(event) && !event.nativeEvent.isComposing) {
            event.preventDefault()
            event.stopPropagation()
            submit()
          }
        }}
      />
      {(failed || tooLong) && (
        <p role="alert" className="text-row text-destructive">
          {tooLong ? 'Select a shorter passage to quote.' : 'Could not save this quote. Check the draft and try again.'}
        </p>
      )}
      <div className="flex justify-end gap-2">
        <Button size="sm" variant="ghost" onClick={close}>
          Cancel
        </Button>
        <Button size="sm" disabled={tooLong} onClick={submit}>
          {initial === undefined ? 'Add to draft' : 'Save changes'}
        </Button>
      </div>
    </PopoverContent>
  )
}
