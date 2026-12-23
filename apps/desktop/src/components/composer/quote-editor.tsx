import { useRef, useState } from 'react'
import { CheckLgIcon, PlusIcon, XIcon } from '@/components/ui/icons'
import { IconButton } from '@/components/ui/icon-button'
import { PopoverContent } from '@/components/ui/popover'
import { cn } from '@/lib/class-names'
import { useFittedHeight } from './use-fitted-height'

export type QuoteView = { quote: string; comment: string }

type Props = {
  quote: string
  /** The saved comment when editing; absent for a new quote. */
  initial?: string
  save: (comment: string) => boolean
  close: () => void
}

/** A small composer over the passage: the card itself is the field, and Enter adds it to the draft. */
export function QuoteEditor({ quote, initial, save, close }: Props) {
  const [comment, setComment] = useState(initial ?? '')
  const [failed, setFailed] = useState(false)
  const adding = initial === undefined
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
      aria-label={adding ? 'Ask in chat' : 'Edit quote'}
      className="flex max-h-(--radix-popover-content-available-height) w-80 max-w-(--radix-popover-content-available-width) flex-col gap-1 overflow-auto p-2 focus-field-within"
      onOpenAutoFocus={(event) => {
        event.preventDefault()
        const field = (event.currentTarget as HTMLElement).querySelector('textarea')
        field?.focus({ preventScroll: true })
        field?.setSelectionRange(field.value.length, field.value.length)
      }}
      onEscapeKeyDown={(event) => {
        if (event.isComposing) event.preventDefault()
      }}
      onInteractOutside={(event) => {
        if (comment !== (initial ?? '')) event.preventDefault()
      }}
      onCloseAutoFocus={(event) => {
        if (!adding) return
        event.preventDefault()
        document
          .querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]:not([data-pane-active="false"] *)')
          ?.focus({ preventScroll: true })
      }}
    >
      <div className="flex shrink-0 items-start gap-2 pl-1">
        {/* A new quote's passage stays marked in the reply, so two lines identify it here. */}
        <blockquote
          className={cn(
            'min-w-0 flex-1 py-0.5 text-xs whitespace-pre-wrap text-muted-foreground break-words',
            adding ? 'line-clamp-2' : 'max-h-28 overflow-auto'
          )}
        >
          {quote}
        </blockquote>
        <IconButton size="2xs" side="top" label="Cancel" className="text-muted-foreground" onClick={close}>
          <XIcon />
        </IconButton>
      </div>
      {/* Where the window leaves little room the field gives way and scrolls; its button stays in view. */}
      <div className="relative flex min-h-control-sm flex-col pr-8 pl-1">
        <CommentField value={comment} onChange={setComment} onSubmit={submit} />
        <IconButton
          variant="default"
          side="top"
          label={adding ? 'Add to draft' : 'Save changes'}
          hint="↵"
          disabled={tooLong}
          className="absolute right-0 bottom-0 rounded-full"
          onClick={submit}
        >
          {adding ? <PlusIcon /> : <CheckLgIcon />}
        </IconButton>
      </div>
      {(failed || tooLong) && (
        <p role="alert" className="px-1 text-row text-destructive">
          {tooLong ? 'Select a shorter passage to quote.' : 'Could not save this quote. Check the draft and try again.'}
        </p>
      )}
    </PopoverContent>
  )
}

/** Its own component, so it measures itself once the popover's portal has mounted it. */
function CommentField({
  value,
  onChange,
  onSubmit
}: {
  value: string
  onChange: (value: string) => void
  onSubmit: () => void
}) {
  const textarea = useRef<HTMLTextAreaElement>(null)
  useFittedHeight(textarea, value)
  return (
    <textarea
      ref={textarea}
      aria-label="Quote comment"
      placeholder="Ask about this…"
      rows={1}
      maxLength={16000}
      value={value}
      // ui-check-ignore bare-outline-none: the card shows focus (focus-field-within)
      className="max-h-42 min-h-control-sm w-full resize-none bg-transparent py-1 text-row outline-none placeholder:text-muted-foreground"
      onChange={(event) => onChange(event.currentTarget.value)}
      onKeyDown={(event) => {
        if (event.key !== 'Enter' || event.shiftKey || event.nativeEvent.isComposing) return
        event.preventDefault()
        event.stopPropagation()
        // The Enter that opened this editor can still be held down.
        if (!event.repeat) onSubmit()
      }}
    />
  )
}
