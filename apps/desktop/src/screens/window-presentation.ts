import { createContext } from 'react'
import type { SessionSource } from '@/app-source/session-source'

/** Reading and display preferences belong to the receiving window. Never
 * expose a file, command, provider or credentials source through this context. */
export const WindowPresentation = createContext<
  Pick<SessionSource, 'appearance' | 'customScenes' | 'settings'> | undefined
>(undefined)
