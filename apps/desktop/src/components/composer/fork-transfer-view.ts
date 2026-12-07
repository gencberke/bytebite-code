// Pending (GEN-67): a fork's work staged for the source's next message (docs/specs/session-fork.md,
// "Bring back"). Nothing is wired yet.

export type StagedTransferView = {
  forkTitle: string
  /** The fork's Turns it covers, formatted: "2 Turns". */
  turnsLabel: string
}

/**
 * Why a Send with the transfer was refused, the draft kept: the composer's own refusal line says
 * it, as for any refused Send; the transfer stays staged.
 */
export function transferBudgetRefusal(sourceTitle: string) {
  return `${sourceTitle} has too little context left to bring this fork back. Compact it or start a new Session.`
}
