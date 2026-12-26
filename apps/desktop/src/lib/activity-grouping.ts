/** Attention lifts actionable Sessions above Working. Last activity divides the rest by day. */
export type ActivityGrouping = { attention: boolean; lastActivity: boolean }

export const defaultActivityGrouping: ActivityGrouping = { attention: true, lastActivity: true }
