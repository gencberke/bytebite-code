import {
  sidebarPreferencesFromSetting,
  type SidebarPreferencesSource
} from '../app-source/sidebar-preferences-source.ts'

/** These choices are personal to this device and pairing, not a remote settings command. */
export function remoteSidebarPreferences(scope: string): SidebarPreferencesSource {
  const key = 'bytebite.remote.sidebar.' + scope
  // What needs the reader comes first on another device.
  const initial = { view: 'activity' }
  let value = sidebarPreferencesFromSetting(initial)
  try {
    value = sidebarPreferencesFromSetting(JSON.parse(localStorage.getItem(key) ?? 'null') ?? initial)
  } catch {
    /* Private browsing may block storage. */
  }
  const listeners = new Set<() => void>()
  return {
    read: () => value,
    subscribe(listener) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },
    async choose(patch) {
      value = sidebarPreferencesFromSetting({ ...value, ...patch })
      for (const listener of listeners) listener()
      try {
        localStorage.setItem(key, JSON.stringify(value))
      } catch {
        /* Keep choices in this window. */
      }
      return {
        commandId: crypto.randomUUID(),
        accepted: true,
        projectId: null,
        sessionId: null,
        turnId: null,
        error: null
      }
    }
  }
}
