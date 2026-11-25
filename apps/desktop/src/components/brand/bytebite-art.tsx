import type { CSSProperties } from 'react'
import { cn } from '@/lib/class-names'
import { bytebiteArt } from './bytebite-art-catalog'

type ByteBiteArtProps = {
  name: keyof typeof bytebiteArt
  /** `hero` above the New session greeting gives way on a short window. */
  size?: 'hero'
  /** Sets the width and the text color that inks the drawing. */
  className?: string
}

/**
 * A ByteBite drawing, inked in the text color (`bytebite-art`), so it follows every theme. It is
 * decoration beside real text: assistive technology skips it.
 */
export function ByteBiteArt({ name, size, className }: ByteBiteArtProps) {
  const art = bytebiteArt[name]
  const style = { '--bytebite-art': `url(${art.src})`, aspectRatio: `${art.width} / ${art.height}` } as CSSProperties
  return (
    <div
      data-slot="bytebite-art"
      data-size={size}
      aria-hidden="true"
      className={cn('bytebite-art', className)}
      style={style}
    />
  )
}
