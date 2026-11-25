import { CheckLgIcon, CopyIcon } from '@/components/ui/icons'
import { useEffect, useState } from 'react'
import { IconButton } from '@/components/ui/icon-button'
import { cn } from '@/lib/class-names'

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
  const [copied, setCopied] = useState(false)
  const [hinted, setHinted] = useState(false)

  useEffect(() => {
    if (!copied) return
    const timer = window.setTimeout(() => setCopied(false), 1200)
    return () => window.clearTimeout(timer)
  }, [copied])

  return (
    <IconButton
      size="xs"
      side="top"
      label={copied ? 'Copied' : label}
      // Clicking closes a tooltip; the confirmation keeps it open until it has been read.
      tooltipOpen={copied || hinted}
      onTooltipOpenChange={setHinted}
      disabled={disabled}
      onClick={() => {
        const value = typeof text === 'function' ? text() : text
        void navigator.clipboard.writeText(value).then(() => setCopied(true))
      }}
      className={cn('text-chat-foreground-faint hover:text-chat-foreground', className)}
    >
      {copied ? <CheckLgIcon className="text-status-success" /> : <CopyIcon />}
    </IconButton>
  )
}
