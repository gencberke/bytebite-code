import { useRef, useState, type ReactNode } from 'react'
import { useFileMentions } from '@/components/composer/file-mentions'
import type { FileMentionsView } from '@/components/composer/composer-view'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { IconButton } from '@/components/ui/icon-button'
import { RowButton } from '@/components/ui/row-button'
import { SearchIcon, XIcon } from '@/components/ui/icons'
import { fileGlyph } from './file-glyph'

// Use the same bounded Rust snapshot as the composer. It is requested only
// while searching, never for each keystroke or on opening Files.
export function FileBrowser({
  children,
  initialSearch,
  rememberSearch,
  actions,
  load,
  onOpen
}: {
  children: ReactNode
  initialSearch?: string
  rememberSearch?: (query: string) => void
  actions: ReactNode
  load?: FileMentionsView['load']
  onOpen: (path: string) => void
}) {
  const input = useRef<HTMLInputElement>(null)
  const [text, update] = useState(initialSearch ?? '')
  const setText = (value: string) => {
    update(value)
    rememberSearch?.(value)
  }
  const query = load ? text.trim().replaceAll('\\', '/') : ''
  const { items, status, onRetry } = useFileMentions({ load }, query || undefined)
  const clear = () => {
    setText('')
    input.current?.focus()
  }
  return (
    <div
      className="flex min-h-0 flex-1 flex-col bg-editor-surface"
      onKeyDown={(event) => {
        if (event.nativeEvent.isComposing || event.altKey || event.ctrlKey || event.metaKey) return
        if (event.key === 'Escape' && text) {
          event.preventDefault()
          event.stopPropagation()
          clear()
        } else if (event.key === '/' && event.target !== input.current && load) {
          event.preventDefault()
          input.current?.focus()
        } else if (query && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
          const results = Array.from(
            event.currentTarget.querySelectorAll<HTMLButtonElement>('button[data-file-result]')
          )
          const index = results.indexOf(event.target as HTMLButtonElement)
          event.preventDefault()
          if (event.key === 'ArrowDown') results[index + 1]?.focus()
          else if (index > 0) results[index - 1]?.focus()
          else input.current?.focus()
        }
      }}
    >
      <div className="flex shrink-0 items-center gap-1 px-2 py-1">
        {load && (
          <div className="flex h-control-sm min-w-0 flex-1 items-center gap-1.5 rounded-md bg-inset px-2 focus-field-within">
            <SearchIcon className="size-3.5 shrink-0 text-muted-foreground" />
            <Input
              ref={input}
              variant="plain"
              className="h-full"
              placeholder="Find a file"
              aria-label="Find a file"
              value={text}
              onChange={(event) => setText(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter' && items[0] && !event.nativeEvent.isComposing) {
                  event.preventDefault()
                  onOpen(items[0].path)
                }
              }}
            />
            {text && (
              <IconButton size="2xs" label="Clear file search" onClick={clear}>
                <XIcon />
              </IconButton>
            )}
          </div>
        )}
        {!query && <div className="ml-auto flex shrink-0 items-center">{actions}</div>}
      </div>
      {query ? (
        <div className="min-h-0 flex-1 overflow-y-auto px-1" aria-label="Matching files" role="group">
          {items.map((item) => {
            const Glyph = fileGlyph(item.token)
            return (
              <RowButton
                key={item.id}
                data-file-result={item.path}
                title={item.path}
                className="h-control-sm px-2 text-row"
                onClick={() => onOpen(item.path)}
              >
                <Glyph className="size-4 shrink-0 text-muted-foreground" />
                <span className="min-w-0 truncate">{item.token}</span>
                {item.description && (
                  <span className="min-w-0 flex-1 truncate text-xs text-muted-foreground">{item.description}</span>
                )}
              </RowButton>
            )
          })}
          {status && (
            <p role="status" className="px-2 py-3 text-xs text-muted-foreground">
              {status}
              {onRetry && (
                <Button variant="ghost" size="xs" onClick={onRetry}>
                  Retry
                </Button>
              )}
            </p>
          )}
        </div>
      ) : (
        children
      )}
    </div>
  )
}
