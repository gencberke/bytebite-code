import { useContext, type ReactNode } from 'react'
import { cn } from '@/lib/class-names'
import { fileDestinations, OpenFileContext } from './file-reference'

/**
 * A file a transcript line names ("Read docs/status.md"), underlined in the line's own muted
 * ink. It opens the file where the reader chose (side panel or editor); with nowhere to open
 * it, it is plain text. It never toggles the row it sits in.
 */
export function FileTargetLink({
  path,
  children,
  className
}: {
  path: string
  children?: ReactNode
  className?: string
}) {
  const openFile = useContext(OpenFileContext)
  if (!openFile) return <span className={cn('min-w-0 truncate', className)}>{children ?? path}</span>
  return (
    // ui-check-ignore raw-button: a file name inside a transcript line keeps the line's text shape, which no control shape does
    <button
      type="button"
      title={`Open ${path} ${fileDestinations[openFile.destination]}`}
      onClick={(event) => {
        event.stopPropagation()
        openFile.open({ path })
      }}
      className={cn(
        'pointer-events-auto select-text min-w-0 cursor-pointer truncate rounded-xs text-left underline decoration-chat-foreground-faint decoration-dotted underline-offset-4 transition-control focus-ring hover:decoration-current',
        className
      )}
    >
      {children ?? path}
    </button>
  )
}
