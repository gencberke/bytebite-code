/** What the Session list remembers while the screen around it changes computers. */
export type ListMemory = {
  collapsed?: ReadonlySet<string | null>
  shelves?: ReadonlyMap<string | null, number>
  scroll: number
}
