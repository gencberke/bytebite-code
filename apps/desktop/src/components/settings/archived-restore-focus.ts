import { useLayoutEffect, useRef, type RefObject } from 'react'
import type { ArchivedSessionRowView } from './session-archive-view'

/**
 * Where focus goes after a Restore in an archived list (Settings, the sidebar): a failed Restore
 * keeps its row and its button, wherever rows archived meanwhile moved it; a restored row hands
 * focus to the next row's Restore. The list's Restore buttons carry `data-archived-restore`.
 * Returns what a Restore button calls before restoring.
 */
export function useArchivedRestoreFocus(
  list: RefObject<HTMLElement | null>,
  rows: ArchivedSessionRowView[] | undefined
) {
  const restoring = useRef<{ id: string; index: number } | undefined>(undefined)
  useLayoutEffect(() => {
    const pending = restoring.current
    if (!pending || !rows) return
    const rowIndex = rows.findIndex((entry) => entry.id === pending.id)
    if (rows[rowIndex]?.restoring) return
    restoring.current = undefined
    const active = document.activeElement
    if (active && active !== document.body && active.isConnected) return
    const buttons = [...(list.current?.querySelectorAll<HTMLElement>('[data-archived-restore]') ?? [])]
    const target = rowIndex !== -1 ? rowIndex : Math.min(pending.index, buttons.length - 1)
    buttons[target]?.focus()
  }, [list, rows])
  return (id: string, index: number) => {
    restoring.current = { id, index }
  }
}
