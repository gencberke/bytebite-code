import { useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { Input } from '@/components/ui/input'
import { cn } from '@/lib/class-names'

type SessionTitleEditorProps = {
  title: string
  onCommit: (title: string) => void
  onCancel: () => void
  /** The text size of the title it replaces, so the row does not jump. */
  className?: string
}

/** Renaming in place: Enter or leaving the field saves, Esc cancels, an empty title is not saved. */
export function SessionTitleEditor({ title, onCommit, onCancel, className }: SessionTitleEditorProps) {
  const [value, setValue] = useState(title)
  const input = useRef<HTMLInputElement>(null)

  useEffect(() => {
    input.current?.focus()
    input.current?.select()
  }, [])

  const commit = () => {
    const next = value.trim()
    if (next && next !== title) onCommit(next)
    else onCancel()
  }
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    event.stopPropagation()
    if (event.key === 'Enter') commit()
    if (event.key === 'Escape') onCancel()
  }

  return (
    <Input
      ref={input}
      aria-label="Session title"
      value={value}
      onChange={(event) => setValue(event.target.value)}
      onKeyDown={onKeyDown}
      onBlur={commit}
      onClick={(event) => event.stopPropagation()}
      className={cn('h-6 min-w-0 flex-1 rounded-sm px-1.5 text-row', className)}
    />
  )
}
