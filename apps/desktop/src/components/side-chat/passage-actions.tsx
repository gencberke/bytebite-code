import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { QuoteEditor, type QuoteView } from '@/components/composer/quote-editor'
import { Button } from '@/components/ui/button'
import { ChatsIcon, FollowupIcon } from '@/components/ui/icons'
import { Popover, PopoverAnchor } from '@/components/ui/popover'

type Passage = { text: string; range: Range; inSideChat: boolean; top: number; left: number }

/** Room for the two actions side by side, so they never leave the window. */
const actionsWidth = 296

/** The selection when it sits inside one settled reply and is still in view. */
function selectedPassage(): Passage | undefined {
  const selection = document.getSelection()
  if (!selection || selection.isCollapsed || selection.rangeCount !== 1) return
  const range = selection.getRangeAt(0)
  const node = range.commonAncestorContainer
  const host = (node instanceof Element ? node : node.parentElement)?.closest(
    '[data-slot="assistant-message"][data-quotable] [data-slot="chat-markdown"]'
  )
  if (!host || host.closest('[data-pane-active="false"]')) return
  const text = selection.toString().trim()
  if (!text) return
  const rect = range.getBoundingClientRect()
  const view = host.closest('[data-slot="history-scroll"], [data-slot="side-chat-scroll"]')?.getBoundingClientRect()
  if (view && (rect.bottom < view.top || rect.top > view.bottom)) return
  return {
    text,
    range: range.cloneRange(),
    inSideChat: host.closest('[data-slot="side-chat"]') !== null,
    left: Math.max(8, Math.min(innerWidth - actionsWidth, rect.left)),
    top: Math.max(8, Math.min(innerHeight - 48, rect.top < 52 ? rect.bottom + 4 : rect.top - 44))
  }
}

/**
 * What a selected passage offers. In the main conversation Ask in chat keeps
 * its place and its editor (`ReplyQuote`), and Ask in side chat joins it. In Side chat the one
 * action takes the passage back to the main draft. Nothing here sends.
 */
export function PassageActions({
  onAskInChat,
  onAskInSideChat,
  onAddToMainDraft
}: {
  onAskInChat: (entry: QuoteView) => boolean
  onAskInSideChat: (text: string) => void
  onAddToMainDraft: (text: string) => void
}) {
  const [passage, setPassage] = useState<Passage>()
  const [editing, setEditing] = useState(false)
  const bar = useRef<HTMLDivElement>(null)
  const showing = !!passage

  useEffect(() => {
    if (editing) return
    const onBar = (target: EventTarget | null) => target instanceof Node && !!bar.current?.contains(target)
    const read = () => setPassage(selectedPassage())
    const clear = () => setPassage(undefined)
    const release = (event: Event) => {
      const { target } = event
      if (onBar(target)) return
      if (target instanceof Element && target.closest('input, textarea, [role="dialog"], [contenteditable]')) return
      read()
    }
    const keyReleased = (event: KeyboardEvent) => {
      if (event.key === 'Shift' || (event.shiftKey && event.key.startsWith('Arrow'))) release(event)
    }
    const dismiss = (event: Event) => {
      if (bar.current && !onBar(event.target)) clear()
    }
    const changed = () => {
      if (bar.current && !onBar(document.activeElement) && !selectedPassage()) clear()
    }
    // An open bar follows its passage; scrolling never opens one.
    const follow = () => {
      if (bar.current) read()
    }
    const keys = (event: KeyboardEvent) => {
      if (!bar.current) return
      if (event.key === 'Escape') {
        event.preventDefault()
        clear()
      }
      if (event.key === 'Tab' && !event.shiftKey && !onBar(document.activeElement)) {
        event.preventDefault()
        bar.current.querySelector('button')?.focus({ preventScroll: true })
      }
    }
    document.addEventListener('pointerup', release)
    document.addEventListener('keyup', keyReleased)
    const stopReading = () => {
      document.removeEventListener('pointerup', release)
      document.removeEventListener('keyup', keyReleased)
    }
    // A closed bar has nothing to reposition or dismiss on every scroll,
    // selection, focus change or keystroke in the application.
    if (!showing) return stopReading
    document.addEventListener('pointerdown', dismiss, true)
    document.addEventListener('focusin', dismiss)
    document.addEventListener('selectionchange', changed)
    document.addEventListener('keydown', keys, true)
    document.addEventListener('scroll', follow, true)
    window.addEventListener('resize', follow)
    return () => {
      stopReading()
      document.removeEventListener('pointerdown', dismiss, true)
      document.removeEventListener('focusin', dismiss)
      document.removeEventListener('selectionchange', changed)
      document.removeEventListener('keydown', keys, true)
      document.removeEventListener('scroll', follow, true)
      window.removeEventListener('resize', follow)
    }
  }, [editing, showing])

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
  const choose = (action: (text: string) => void) => {
    document.getSelection()?.removeAllRanges()
    close()
    action(passage.text)
  }

  return createPortal(
    editing ? (
      <Popover modal open onOpenChange={(open) => !open && close()}>
        <PopoverAnchor className="fixed h-control-lg" style={position} />
        <QuoteEditor
          quote={passage.text}
          save={(comment) => onAskInChat({ quote: passage.text, comment })}
          close={close}
        />
      </Popover>
    ) : (
      <div
        ref={bar}
        role="group"
        aria-label="Selected passage"
        style={position}
        className="surface-floating fixed z-50 flex gap-1 p-1"
        // Keep the selection while a button is pressed.
        onMouseDown={(event) => event.preventDefault()}
      >
        {passage.inSideChat ? (
          <Button variant="ghost" size="sm" onClick={() => choose(onAddToMainDraft)}>
            <FollowupIcon /> Add to main draft
          </Button>
        ) : (
          <>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => {
                setEditing(true)
                document.getSelection()?.removeAllRanges()
              }}
            >
              <FollowupIcon /> Ask in chat
            </Button>
            <Button variant="ghost" size="sm" onClick={() => choose(onAskInSideChat)}>
              <ChatsIcon /> Ask in side chat
            </Button>
          </>
        )}
      </div>
    ),
    document.body
  )
}
