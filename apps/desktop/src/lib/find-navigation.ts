export type FindMatch = { turnId: string; itemId: string; query: string; occurrence: number }
export type FindNavigation = FindMatch & {
  textRevision: string
  sequence: number
  cancel(): void
  finish(found?: boolean | 'error'): boolean | void
}
