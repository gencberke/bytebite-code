import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { QuoteEditor, type QuoteView } from '@/components/composer/quote-editor'
import { Popover, PopoverAnchor } from '@/components/ui/popover'
import { Button } from '@/components/ui/button'
import { FollowupIcon } from '@/components/ui/icons'

type Passage = { text: string; host: Element; range: Range; top: number; left: number }

/** One selection listener for the open Session. Never quote across messages or from a dialog. */
function selectedPassage(): Passage | undefined {
  const selection = document.getSelection()
  if (!selection || selection.isCollapsed || selection.rangeCount !== 1) return
  const range = selection.getRangeAt(0)
  const node = range.commonAncestorContainer
  const host = (node instanceof Element ? node : node.parentElement)?.closest(
    '[data-slot="assistant-message"][data-quotable] [data-slot="chat-markdown"]'
  )
  if (!host || !range.getBoundingClientRect) return
  const text = selection.toString().trim()
  if (!text) return
  const rect = range.getBoundingClientRect()
  return {
    text,
    host,
    range: range.cloneRange(),
    left: Math.max(8, Math.min(innerWidth - 128, rect.left)),
    top: Math.max(8, Math.min(innerHeight - 40, rect.top < 44 ? rect.bottom + 4 : rect.top - 36))
  }
}

export function ReplyQuote({ save }: { save(entry: QuoteView): boolean }) {
  const [editing, setEditing] = useState(false)
  const [passage, setPassage] = useState<Passage>()
  const button = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    if (editing) return
    const select = (event: Event) => {
      if (event.target instanceof Node && button.current?.contains(event.target)) return
      const target = event.target
      if (target instanceof Element && target.closest('input, textarea, [role="dialog"], [contenteditable]')) return
      // The release target can be a file link or padding. Only the range defines the passage.
      setPassage(selectedPassage())
    }
    const release = (event: KeyboardEvent) => {
      if (event.key === 'Shift' || (event.shiftKey && event.key.startsWith('Arrow'))) select(event)
    }
    document.addEventListener('pointerup', select)
    document.addEventListener('keyup', release)
    return () => {
      document.removeEventListener('pointerup', select)
      document.removeEventListener('keyup', release)
    }
  }, [editing])
  useEffect(() => {
    if (!passage || editing) return
    const clear = () => setPassage(undefined)
    const onButton = (target: EventTarget | null) => target instanceof Node && button.current?.contains(target)
    const dismiss = (event: Event) => {
      if (button.current && !onButton(event.target)) clear()
    }
    const keys = (event: KeyboardEvent) => {
      if (event.key === 'Escape' || (button.current && event.key.startsWith('Arrow') && !event.shiftKey)) clear()
      // Escape that dismisses the shown button does nothing else, such as arming Stop in the message box.
      if (event.key === 'Escape' && button.current) event.preventDefault()
      if (
        event.key === 'Tab' &&
        !event.shiftKey &&
        button.current &&
        document.activeElement !== button.current &&
        selectedPassage()
      ) {
        event.preventDefault()
        button.current.focus({ preventScroll: true })
      }
    }
    const changed = () => {
      if (document.activeElement === button.current) return
      const current = selectedPassage()
      if (current?.host !== passage.host || current.text !== passage.text) setPassage(undefined)
    }
    document.addEventListener('selectionchange', changed)
    document.addEventListener('focusin', dismiss)
    document.addEventListener('pointerdown', dismiss, true)
    document.addEventListener('keydown', keys, true)
    document.addEventListener('scroll', clear, true)
    window.addEventListener('resize', clear)
    return () => {
      document.removeEventListener('selectionchange', changed)
      document.removeEventListener('focusin', dismiss)
      document.removeEventListener('pointerdown', dismiss, true)
      document.removeEventListener('keydown', keys, true)
      document.removeEventListener('scroll', clear, true)
      window.removeEventListener('resize', clear)
    }
  }, [passage, editing])
  // The editor takes the selection with the focus; the passage stays marked while it is open.
  useEffect(() => {
    if (!passage || !editing || typeof Highlight === 'undefined') return
    CSS.highlights.set('quoted-passage', new Highlight(passage.range))
    return () => void CSS.highlights.delete('quoted-passage')
  }, [passage, editing])
  if (!passage) return null
  const position = { left: passage.left, top: passage.top }
  const close = () => {
    setPassage(undefined)
    setEditing(false)
  }
  return createPortal(
    editing ? (
      <Popover
        modal
        open
        onOpenChange={(open) => {
          if (!open) close()
        }}
      >
        <PopoverAnchor className="fixed h-control-sm" style={position} />
        <QuoteEditor quote={passage.text} save={(comment) => save({ quote: passage.text, comment })} close={close} />
      </Popover>
    ) : (
      <Button
        ref={button}
        variant="ghost"
        size="sm"
        className="surface-floating fixed z-50"
        style={position}
        onPointerDown={(event) => event.preventDefault()}
        onClick={() => {
          if (!passage.host.isConnected) return close()
          setEditing(true)
          document.getSelection()?.removeAllRanges()
        }}
      >
        <FollowupIcon /> Ask in chat
      </Button>
    ),
    document.body
  )
}
