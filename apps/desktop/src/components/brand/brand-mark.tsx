// Design (pending, GEN-289): the app's mark at the size of a control, for the floating layout's rail.
import solidHammerhead from '@/assets/brand/hammerhead-solid.svg'
import { cn } from '@/lib/class-names'

/** `bright`: the app icon's own contrast. `quiet`: a recessed tile, the animal in the text color. */
export type BrandMarkTone = 'bright' | 'quiet'

const tones = {
  bright: { tile: 'bg-sidebar-foreground', animal: 'bg-sidebar' },
  quiet: { tile: 'surface-recess', animal: 'bg-sidebar-foreground' }
} as const

/**
 * The app icon in small: the Solid hammerhead entering from the right, its eyes cut out, on a
 * tile (D-57). Monochrome. Bright, the default: the tile takes the text color and the animal the
 * surface's tone, so it is the dark icon in light themes and its negative in dark ones. Quiet (a
 * choice for the owner, GEN-289): the tile is one more recess step and the animal takes the text
 * color, so the mark sits in the rail like its icons. It names the app for assistive technology,
 * since no other text on the screen does.
 */
export function BrandMark({ tone = 'bright', className }: { tone?: BrandMarkTone; className?: string }) {
  // Vite inlines small SVGs as data URLs; quote it so CSS keeps the whole URL.
  const image = `url(${JSON.stringify(solidHammerhead)})`
  return (
    <span
      data-slot="brand-mark"
      data-tone={tone}
      role="img"
      aria-label="ByteBite Code"
      className={cn('flex size-control-sm shrink-0 overflow-hidden rounded-md', tones[tone].tile, className)}
    >
      <span
        aria-hidden="true"
        className={cn('size-full', tones[tone].animal)}
        style={{
          maskImage: image,
          WebkitMaskImage: image,
          maskSize: 'cover',
          WebkitMaskSize: 'cover',
          maskRepeat: 'no-repeat',
          WebkitMaskRepeat: 'no-repeat'
        }}
      />
    </span>
  )
}
