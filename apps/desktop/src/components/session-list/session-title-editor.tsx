import { useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { Input } from '@/components/ui/input'
import { cn } from '@/lib/class-names'

type SessionTitleEditorProps = {
  title: string
  onCommit: (title: string) => void
  onCancel: () => void
  /** The text size of the title it replaces, so the row does not jump. */
  className?: string
  label?: string
}

/** Renaming in place: Enter or leaving the field saves, Esc cancels, an empty title is not saved. */
export function SessionTitleEditor({
  title,
  onCommit,
  onCancel,
  className,
  label = 'Session title'
}: SessionTitleEditorProps) {
  const [value, setValue] = useState(title)
  const input = useRef<HTMLInputElement>(null)
  const finished = useRef(false)

  useEffect(() => {
    input.current?.focus()
    input.current?.select()
  }, [])

  const commit = () => {
    if (finished.current) return
    finished.current = true
    const next = value.trim()
    if (next && next !== title) onCommit(next)
    else onCancel()
  }
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    event.stopPropagation()
    if (event.nativeEvent.isComposing) return
    if (event.key === 'Enter') commit()
    if (event.key === 'Escape') {
      finished.current = true
      onCancel()
    }
  }

  return (
    <Input
      ref={input}
      aria-label={label}
      value={value}
      onChange={(event) => setValue(event.target.value)}
      onKeyDown={onKeyDown}
      onBlur={commit}
      onClick={(event) => event.stopPropagation()}
      className={cn('h-control-xs min-w-0 flex-1 rounded-md px-1.5 text-row', className)}
    />
  )
}
