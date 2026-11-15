import { Check, Copy } from 'lucide-react'
import { useEffect, useState } from 'react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/class-names'

/** Icon button that copies text and confirms with a check for a moment. */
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

  useEffect(() => {
    if (!copied) return
    const timer = window.setTimeout(() => setCopied(false), 1200)
    return () => window.clearTimeout(timer)
  }, [copied])

  return (
    <Button
      variant="ghost"
      size="icon-xs"
      aria-label={copied ? 'Copied' : label}
      disabled={disabled}
      onClick={() => void navigator.clipboard.writeText(text).then(() => setCopied(true))}
      className={cn('text-chat-foreground-faint hover:text-chat-foreground', className)}
    >
      {copied ? <Check /> : <Copy />}
    </Button>
  )
}
