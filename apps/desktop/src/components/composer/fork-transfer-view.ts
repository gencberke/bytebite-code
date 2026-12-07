// Pending (GEN-67): a fork's work staged for the source's next message (docs/specs/session-fork.md,
// "Bring back"). Nothing is wired yet.

export type StagedTransferView = {
  forkTitle: string
  /** The fork's Turns it covers, formatted: "2 Turns". */
  turnsLabel: string
  /**
   * Why the last Send was refused with the draft kept, such as too little context left. The
   * transfer stays staged.
   */
  refusal?: string
}
