import { useLayoutEffect, useState } from 'react'

type Width = { initial: number; min: number; max: number }

// Fixtures stay at their specified sizes. Native test runs opt in with an isolated name.
function layoutKey() {
  if (import.meta.env?.VITE_BYTEBITE_CODE_ACCEPTANCE === '1') {
    return (window as Window & { __BYTEBITE_CODE_LAYOUT__?: string }).__BYTEBITE_CODE_LAYOUT__
  }
  // Existing installations store panel widths under this key.
  return 'sphyrna.windowLayout.v1'
}

function usePreference<T extends number | boolean>(field: string, initial: T, bounds?: Width, remember = true) {
  const prefix = remember && layoutKey()
  const key = prefix && `${prefix}.${field}`
  const [value, setValue] = useState<T>(() => {
    if (!key) return initial
    try {
      const saved = JSON.parse(window.localStorage.getItem(key) ?? 'null')
      if (bounds ? Number.isFinite(saved) && saved >= bounds.min && saved <= bounds.max : typeof saved === 'boolean')
        return saved
    } catch {
      // Storage may be unavailable or contain an unreadable preference.
    }
    return initial
  })
  useLayoutEffect(() => {
    if (!key) return
    try {
      window.localStorage.setItem(key, JSON.stringify(value))
    } catch {
      // Resizing and toggling still work for this launch.
    }
  }, [key, value])
  return [value, setValue] as const
}

export function useSidebarCollapsed(remember = true) {
  return usePreference<boolean>('collapsed', false, undefined, remember)
}

export function usePanelWidth(
  field: 'sidebar' | 'workspace' | 'dashboard.overview' | 'dashboard.reading',
  bounds: Width,
  remember: boolean
) {
  const [saved, save] = usePreference(field, bounds.initial, bounds, remember)
  const [preview, setPreview] = useState<number>()
  return [
    preview ?? saved,
    (width: number, dragging = false) => {
      setPreview(dragging ? width : undefined)
      if (!dragging) save(width)
    }
  ] as const
}
