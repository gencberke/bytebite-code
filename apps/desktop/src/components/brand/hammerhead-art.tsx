import { cn } from '@/lib/class-names'
import { bytebitePoses, hammerheadTurn } from './hammerhead-sketches'

/** The approved Turn, or one of ByteBite's other poses (pending, GEN-271). */
export type HammerheadPose = 'turn' | keyof typeof bytebitePoses

type HammerheadArtProps = {
  /** `mark` above an empty surface's title; `hero` above the New session greeting. */
  size: 'mark' | 'hero'
  /** The Turn draws the same text at both sizes; the other poses have a bolder build for `mark`. */
  pose?: HammerheadPose
  className?: string
}

/**
 * The app's mark: the ASCII hammerhead, still. It is text in the mono face, inked in the text
 * color (`ascii-art`), so it follows every theme and draws once, with no canvas and no frames.
 */
export function HammerheadArt({ size, pose = 'turn', className }: HammerheadArtProps) {
  return (
    <pre
      data-slot="hammerhead-art"
      data-size={size}
      data-pose={pose}
      aria-hidden="true"
      className={cn('ascii-art', className)}
    >
      {pose === 'turn' ? hammerheadTurn : bytebitePoses[pose][size]}
    </pre>
  )
}
