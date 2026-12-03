import { createContext, useContext } from 'react'

/**
 * Which window frame the app draws (GEN-290, temporary). `classic` is today's approved shell
 * (`AppShell`); `floating` is the floating layout being wired behind this switch until it is
 * approved and made the default, when this module and the classic frame go. It is chosen at
 * build time with `VITE_SPHYRNA_FRAME=floating`; nothing else reads that variable.
 */
export type WindowFrame = 'classic' | 'floating'

/** The frame this build starts with, read once. */
export const startupFrame: WindowFrame = import.meta.env?.VITE_SPHYRNA_FRAME === 'floating' ? 'floating' : 'classic'

/** The frame the screens draw: the build's by default; tests provide the one they exercise. */
export const WindowFrameContext = createContext<WindowFrame>(startupFrame)

export function useWindowFrame() {
  return useContext(WindowFrameContext)
}
