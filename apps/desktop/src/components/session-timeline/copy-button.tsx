import { Check, Copy } from 'lucide-react'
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
  text: string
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
      onClick={() => void navigator.clipboard.writeText(text).then(() => setCopied(true))}
      className={cn('text-chat-foreground-faint hover:text-chat-foreground', className)}
    >
      {copied ? <Check className="text-status-success" /> : <Copy />}
    </IconButton>
  )
}
