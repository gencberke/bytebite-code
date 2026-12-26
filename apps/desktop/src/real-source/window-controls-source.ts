import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { isWindowsPlatform } from '@/lib/desktop-platform'

type WindowState = { maximized: boolean; active: boolean; maximizeState?: 'hover' | 'pressed' }

export function windowControlsSource() {
  const host = getCurrentWindow()

  function follow(update: (state: WindowState) => void) {
    let state: WindowState = { maximized: false, active: true }
    let revision = 0
    let stopped = false
    let frame: number | undefined
    const read = async () => {
      if (stopped) return
      const request = ++revision
      const maximized = await host.isMaximized()
      const active = document.hasFocus()
      if (!stopped && request === revision && (maximized !== state.maximized || active !== state.active)) {
        state = { ...state, maximized, active }
        update(state)
      }
    }
    const scheduleRead = () => {
      if (stopped || frame !== undefined) return
      frame = requestAnimationFrame(() => {
        frame = undefined
        void read()
      })
    }
    // WebView2 can regain focus after restore without a matching Tauri focus event.
    window.addEventListener('focus', read)
    window.addEventListener('blur', read)
    const resized = host.onResized(scheduleRead)
    const stopSnap = isWindowsPlatform
      ? followSnapTarget((maximizeState) => {
          if (stopped || maximizeState === state.maximizeState) return
          state = { ...state, maximizeState }
          update(state)
        })
      : undefined
    // Subscribe before the initial read so a restore during startup can't be missed.
    void resized.then(() => {
      if (!stopped) void read()
    })
    return () => {
      stopped = true
      if (frame !== undefined) cancelAnimationFrame(frame)
      window.removeEventListener('focus', read)
      window.removeEventListener('blur', read)
      stopSnap?.()
      void resized.then((stop) => stop())
    }
  }

  return {
    follow,
    minimize: () => host.minimize(),
    toggleMaximize: () => host.toggleMaximize(),
    // Request a normal close. The host can veto it while work is running.
    close: () => host.close()
  }
}

// Only Windows hands the Maximize hit target to the system for Snap layouts.
function followSnapTarget(update: (state: WindowState['maximizeState']) => void) {
  const unlisten = listen<'hover' | 'pressed' | null>('maximize-state', ({ payload }) => update(payload ?? undefined))
  // Anchor to the client right edge so native input follows interactive resizing.
  // A dialog can move the controls to another portal, so re-observe the live button.
  let observedButton: Element | null = null
  let boundsFrame: number | undefined
  const sendBounds = () => {
    boundsFrame = undefined
    const rect = document.querySelector('[data-window-maximize]')?.getBoundingClientRect()
    if (!rect?.width) return
    // innerWidth rounds to whole CSS pixels on fractional display scales.
    const edge = document.documentElement.getBoundingClientRect().right
    const { left, right, top, bottom } = rect
    void invoke('set_maximize_target', {
      bounds: { left: left - edge, right: right - edge, top, bottom }
    }).catch(() => undefined)
  }
  const scheduleBounds = () => {
    if (boundsFrame !== undefined) return
    boundsFrame = requestAnimationFrame(sendBounds)
  }
  const observer = new ResizeObserver(scheduleBounds)
  observer.observe(document.documentElement)
  const syncButton = () => {
    const next = document.querySelector('[data-window-maximize]')
    if (next === observedButton) return
    if (observedButton) observer.unobserve(observedButton)
    observedButton = next
    if (observedButton) observer.observe(observedButton)
    scheduleBounds()
  }
  syncButton()
  const mutations = new MutationObserver(syncButton)
  mutations.observe(document.body, { childList: true })
  return () => {
    if (boundsFrame !== undefined) cancelAnimationFrame(boundsFrame)
    mutations.disconnect()
    observer.disconnect()
    void unlisten.then((stop) => stop())
  }
}
