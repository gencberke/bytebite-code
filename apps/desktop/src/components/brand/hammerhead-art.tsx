import { cn } from '@/lib/class-names'
import { risingHammerhead } from './hammerhead-art-frame'

type HammerheadArtProps = {
  /** `mark` above an empty surface's title; `hero` faint behind the New session canvas. */
  size: 'mark' | 'hero'
  className?: string
}

/**
 * The app's mark: the ASCII hammerhead, still. It is text in the mono face, inked in the text
 * color (`ascii-art`), so it follows every theme and draws once, with no canvas and no frames.
 */
export function HammerheadArt({ size, className }: HammerheadArtProps) {
  return (
    <pre data-slot="hammerhead-art" data-size={size} aria-hidden="true" className={cn('ascii-art', className)}>
      {risingHammerhead}
    </pre>
  )
}
