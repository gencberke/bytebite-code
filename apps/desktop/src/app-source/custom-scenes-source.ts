import type { CustomScenes } from '../generated/contracts'

/** The user's scenes folder as last read, with the reason when the last read failed. */
export type CustomScenesState = CustomScenes & { error?: string }

export interface CustomScenesSource {
  read(): CustomScenesState
  subscribe(listener: () => void): () => void
  /** Reads the folder again. It settles once the read has, and never rejects. */
  refresh(): Promise<void>
  openFolder(): Promise<void>
}
