import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { Button } from '@/components/ui/button'
import { FollowupIcon } from '@/components/ui/icons'

type Passage = { text: string; host: Element; top: number; left: number }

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
    left: Math.max(8, Math.min(innerWidth - 104, rect.left)),
    top: rect.top < 44 ? rect.bottom + 4 : rect.top - 36
  }
}

export function ReplyQuote({ append }: { append(text: string): void }) {
  const [passage, setPassage] = useState<Passage>()
  const button = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    const select = (event: Event) => {
      if (event.target instanceof Node && button.current?.contains(event.target)) return
      const target = event.target
      if (target instanceof Element && target.closest('input, textarea, button, [role="dialog"], [contenteditable]'))
        return
      const current = selectedPassage()
      if (current && (target === document.body || (target instanceof Node && current.host.contains(target))))
        setPassage(current)
      else if (button.current) setPassage(undefined)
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
  }, [])
  useEffect(() => {
    if (!passage) return
    const clear = () => setPassage(undefined)
    const onButton = (target: EventTarget | null) => target instanceof Node && button.current?.contains(target)
    const dismiss = (event: Event) => {
      if (button.current && !onButton(event.target)) clear()
    }
    const keys = (event: KeyboardEvent) => {
      if (event.key === 'Escape' || (button.current && event.key.startsWith('Arrow') && !event.shiftKey)) clear()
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
  }, [passage])
  if (!passage) return null
  return createPortal(
    <Button
      ref={button}
      variant="ghost"
      size="sm"
      className="surface-floating fixed z-50"
      style={{ left: passage.left, top: passage.top }}
      onPointerDown={(event) => event.preventDefault()}
      onClick={() => {
        setPassage(undefined)
        if (!passage.host.isConnected) return
        const field = document.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')
        if (!field || field.readOnly || field.disabled) return
        document.getSelection()?.removeAllRanges()
        append(
          passage.text
            .split(/\r?\n/)
            .map((line) => '> ' + line)
            .join('\n') + '\n\n'
        )
        field.focus({ preventScroll: true })
        requestAnimationFrame(() => {
          if (document.activeElement === field) field.setSelectionRange(field.value.length, field.value.length)
        })
      }}
    >
      <FollowupIcon /> Quote
    </Button>,
    document.body
  )
}
