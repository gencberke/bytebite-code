import { ArrowLeftIcon, ArrowRightIcon } from '@/components/ui/icons'
import { ShortcutHint } from '@/components/shortcuts/shortcut-hint'
import { IconButton } from '@/components/ui/icon-button'

/** Back and Forward through the places opened in this window (D-59), at the sidebar's right edge. */
export function NavigationButtons({
  canGoBack,
  canGoForward,
  onBack,
  onForward
}: {
  canGoBack: boolean
  canGoForward: boolean
  onBack: () => void
  onForward: () => void
}) {
  return (
    <>
      <IconButton
        label="Back"
        hint={<ShortcutHint id="navigate-back" />}
        disabled={!canGoBack}
        onClick={onBack}
        className="text-sidebar-secondary-foreground"
      >
        <ArrowLeftIcon />
      </IconButton>
      <IconButton
        label="Forward"
        hint={<ShortcutHint id="navigate-forward" />}
        disabled={!canGoForward}
        onClick={onForward}
        className="text-sidebar-secondary-foreground"
      >
        <ArrowRightIcon />
      </IconButton>
    </>
  )
}
