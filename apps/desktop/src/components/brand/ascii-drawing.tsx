// Design (pending, GEN-270): the ByteBite drawings as characters.
import { cn } from '@/lib/class-names'

type AsciiDrawingProps = {
  /** The drawing: rows of characters, from `bytebiteAscii`. */
  text: string
  /** `mark` beside an empty surface's title; `hero` above the New session greeting. */
  size: 'mark' | 'hero'
  className?: string
}

/**
 * A ByteBite drawing made of characters, in the manner of the ASCII hammerhead. It is text in the
 * mono face, inked in the text color (`ascii-art`), so it follows every theme and lets whatever is
 * behind the window show through. It is decoration beside real text: assistive technology skips it.
 */
export function AsciiDrawing({ text, size, className }: AsciiDrawingProps) {
  return (
    <pre data-slot="ascii-drawing" data-size={size} aria-hidden="true" className={cn('ascii-art', className)}>
      {text}
    </pre>
  )
}
