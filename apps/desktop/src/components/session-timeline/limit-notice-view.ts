/** A Turn the provider stopped at the account's usage limit (GEN-72), as its notice shows it. */
export type LimitNoticeView = {
  /** The reset in the reader's local time, already worded ("2:30 PM", "Dec 7, 2:30 PM"). */
  resetLabel?: string
  /** The reported reset has already passed. */
  resetPassed?: boolean
  /** The Session continues by itself at the reset. */
  autoResume: boolean
  /** Resume at reset can be chosen: the reset lies ahead and nothing is armed. */
  canArm: boolean
  /** Why the last automatic resume did not start. */
  obstacle?: string
  /** The provider's own message, behind Details. */
  details?: string
  /** The notice belongs to an earlier Turn; it offers no actions. */
  past?: boolean
}

export type LimitNoticeActions = {
  onResume(): void
  onArm(): void
  onCancel(): void
}
