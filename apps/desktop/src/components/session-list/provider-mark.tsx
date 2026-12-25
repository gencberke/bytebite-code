import antigravityColor from '@/assets/provider-marks/antigravity-color.svg'
import antigravityMark from '@/assets/provider-marks/antigravity.svg'
import claudeMark from '@/assets/provider-marks/claude.svg'
import openaiMark from '@/assets/provider-marks/openai.svg'
import opencodeMark from '@/assets/provider-marks/opencode.svg'
import { cn } from '@/lib/class-names'
import type { ProviderMarkId, ProviderView } from './session-list-view'

// The model makers' marks, not the harnesses' (orca-screens.md, answer 20), with colors set
// by Appearance. OpenCode, which runs many makers' models,
// shows its own mark (owner, 2026-12-06). Every provider gets the same size and treatment (D-9).
const shape: Record<ProviderMarkId, ReturnType<typeof maskStyle>> = {
  antigravity: maskStyle(antigravityMark),
  claude: maskStyle(claudeMark),
  codex: maskStyle(openaiMark),
  opencode: maskStyle(opencodeMark)
}

export function ProviderMark({
  provider,
  className,
  iconClassName
}: {
  provider: ProviderView
  className?: string
  iconClassName?: string
}) {
  if (!provider.mark) return <span className="sr-only">{provider.name}</span>
  const colorMark = provider.mark === 'antigravity'
  return (
    <span data-slot="provider-mark" title={provider.name} className={cn('flex shrink-0', className)}>
      {colorMark && (
        <img alt="" src={antigravityColor} className={cn('size-3.5 provider-mono:hidden', iconClassName)} />
      )}
      <span
        aria-hidden="true"
        className={cn(
          'size-3.5 provider-mono:bg-current',
          colorMark
            ? 'hidden provider-mono:block'
            : provider.mark === 'claude'
              ? 'bg-provider-claude'
              : 'bg-foreground',
          iconClassName
        )}
        style={shape[provider.mark]}
      />
      <span className="sr-only">{provider.name}</span>
    </span>
  )
}

function maskStyle(url: string) {
  // Vite inlines small SVGs as data URLs; quote it so CSS keeps the whole URL.
  const image = `url(${JSON.stringify(url)})`
  return {
    maskImage: image,
    WebkitMaskImage: image,
    maskSize: 'contain',
    WebkitMaskSize: 'contain',
    maskRepeat: 'no-repeat',
    WebkitMaskRepeat: 'no-repeat',
    maskPosition: 'center',
    WebkitMaskPosition: 'center'
  }
}
