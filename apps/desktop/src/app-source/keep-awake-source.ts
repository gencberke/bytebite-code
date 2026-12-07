import type { CommandReceipt, KeepAwakeMode, KeepAwakeStatus } from '../generated/contracts'

/**
 * Keep awake (GEN-44): the host holds macOS's sleep assertion as the saved mode asks and reports
 * whether it holds it. `read` is undefined until the host has answered, and stays so in a build
 * without Keep awake.
 */
export interface KeepAwakeSource {
  read(): KeepAwakeStatus | undefined
  subscribe(listener: () => void): () => void
  /** Saves the mode; the host applies the saved value and its status follows. */
  setMode(mode: KeepAwakeMode, commandId: string): Promise<CommandReceipt>
}
