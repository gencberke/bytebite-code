// Design (pending proposal, GEN-289; not approved, not wired into the app): what covers the
// floating layout while a window-sized surface is open over it.
import type { ReactNode } from 'react'
import { cn } from '@/lib/class-names'

/**
 * The dimmed, softly blurred window behind Settings, a dialog or the search palette, after the
 * dialog recipe (`bg-scrim backdrop-blur-xs`), drawn inside the frame so a fixture shows it at
 * the window's size. In the app the `Dialog` primitive's own overlay does this; the surface on
 * it stays the dialog's. `center` places a dialog or Settings in the middle; `top` places the
 * palette under the window bar, where the palette opens.
 */
export function FloatingOverlay({ align = 'center', children }: { align?: 'center' | 'top'; children: ReactNode }) {
  return (
    <div
      data-slot="floating-overlay"
      className={cn(
        'absolute inset-0 z-50 flex justify-center bg-scrim px-8 backdrop-blur-xs',
        align === 'center' ? 'items-center' : 'items-start pt-24'
      )}
    >
      {children}
    </div>
  )
}
