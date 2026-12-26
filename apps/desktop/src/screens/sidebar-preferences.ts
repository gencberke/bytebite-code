import { useCallback, useSyncExternalStore } from 'react'
import type { SessionController } from '@/app/session-controller'
import type { SidebarPreferences } from '@/app-source/sidebar-preferences-source'
import { sidebarPreferenceFailed } from '@/components/session-list/session-list-wording'

/** The sidebar view and Activity grouping in use, or undefined where the source cannot save them. */
export function useSidebarPreferences(controller: SessionController): SidebarPreferences | undefined {
  const source = controller.source.sidebarPreferences
  const subscribe = useCallback((listener: () => void) => source?.subscribe(listener) ?? (() => {}), [source])
  return useSyncExternalStore(subscribe, () => source?.read())
}

/**
 * Chooses the sidebar view or Activity grouping from the toggle, a shortcut or Settings. It only changes
 * what the sidebar lists: the selected Session stays and nothing is marked read. A refused save
 * reports where the user is, as the sidebar's other actions do, after the source restored the last
 * saved choice.
 */
export function chooseSidebar(controller: SessionController, patch: Partial<SidebarPreferences>) {
  const source = controller.source.sidebarPreferences
  if (!source) return
  const current = source.read()
  if (Object.entries(patch).every(([key, value]) => current[key as keyof SidebarPreferences] === value)) return
  void controller.workAction(async () => {
    const receipt = await source.choose(patch)
    return receipt.accepted ? receipt : { ...receipt, error: sidebarPreferenceFailed(receipt.error) }
  })
}
