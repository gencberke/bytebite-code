import { CheckLgIcon, CopyIcon } from '@/components/ui/icons'
import { createContext, useContext, useEffect, useState } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { cn } from '@/lib/class-names'

export const ClipboardWriter = createContext((text: string) => navigator.clipboard.writeText(text))

/**
 * Icon button that copies text. It confirms where the reader is already looking: the icon
 * turns into a check and the tooltip says "Copied" for a moment.
 */
export function CopyButton({
  text,
  label,
  className,
  disabled
}: {
  /** A reader can defer preparing a large value until the clipboard click. */
  text: string | (() => string)
  label: string
  className?: string
  disabled?: boolean
}) {
  const writeText = useContext(ClipboardWriter)
  const [feedback, setFeedback] = useState<'Copied' | 'Copy failed'>()
  const [hinted, setHinted] = useState(false)

  useEffect(() => {
    if (!feedback) return
    const timer = window.setTimeout(() => setFeedback(undefined), 1200)
    return () => window.clearTimeout(timer)
  }, [feedback])

  return (
    <IconButton
      size="xs"
      side="top"
      label={feedback ?? label}
      // Clicking closes a tooltip; keep the result visible long enough to read.
      tooltipOpen={!!feedback || hinted}
      onTooltipOpenChange={setHinted}
      disabled={disabled}
      onClick={async () => {
        try {
          await writeText(typeof text === 'function' ? text() : text)
          setFeedback('Copied')
        } catch {
          setFeedback('Copy failed')
        }
      }}
      className={cn('text-chat-foreground-faint hover:text-chat-foreground', className)}
    >
      {feedback === 'Copied' ? <CheckLgIcon className="text-status-success" /> : <CopyIcon />}
    </IconButton>
  )
}
