/** Window-only anchor without DOM nodes. Re-resolve it after reflow or a tab move. */
export type ReadingPosition = {
  turnId: string
  itemId?: string
  entryId?: string
  offset: number
  entryOffset?: number
  turnOffset: number
  sessionId?: string
  inherited: boolean
  /** Open the fork at its first own Turn before restoring a source Turn. */
  forkStart?: string
}
