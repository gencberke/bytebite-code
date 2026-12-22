import { createContext, useContext, useLayoutEffect, useState } from 'react'

/** What the user folded (`false`) or opened (`true`), by the ID of each row the fold covers. */
export type FoldMemory = Map<string, boolean>

/** The app's fold choices. Without one, as in fixtures, a choice lasts while its row is mounted. */
export const FoldMemoryContext = createContext<FoldMemory | undefined>(undefined)

/**
 * Open or folded as the user last left it, even after paging or another Session unmounted the row.
 * `openByDefault` applies only until they choose. A group is found again by any of its `ids`, so
 * it keeps the choice while members join and leave.
 */
export function useRememberedFold(
  ids: readonly string[],
  openByDefault: boolean
): [boolean, (expanded: boolean) => void] {
  const memory = useContext(FoldMemoryContext)
  const [choice, setChoice] = useState(() => ids.map((id) => memory?.get(id)).find((saved) => saved !== undefined))
  const key = ids.join('\n')
  useLayoutEffect(() => {
    if (!memory || choice === undefined || !key) return
    for (const id of key.split('\n')) memory.set(id, choice)
  }, [memory, choice, key])
  return [choice ?? openByDefault, setChoice]
}
