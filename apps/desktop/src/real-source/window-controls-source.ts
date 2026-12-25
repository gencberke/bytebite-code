import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'

type WindowState = { maximized: boolean; active: boolean; maximizeState?: 'hover' | 'pressed' }

export function windowControlsSource() {
  const host = getCurrentWindow()

  function follow(update: (state: WindowState) => void) {
    let state: WindowState = { maximized: false, active: true }
    let revision = 0
    let stopped = false
    const read = async () => {
      const request = ++revision
      const maximized = await host.isMaximized()
      const active = document.hasFocus()
      if (!stopped && request === revision) {
        state = { ...state, maximized, active }
        update(state)
      }
    }
    // WebView2 can regain focus after restore without a matching Tauri focus event.
    window.addEventListener('focus', read)
    window.addEventListener('blur', read)
    const listeners = [
      host.onResized(read),
      listen<'hover' | 'pressed' | null>('maximize-state', ({ payload }) => {
        if (stopped) return
        state = { ...state, maximizeState: payload ?? undefined }
        update(state)
      })
    ]

    // Anchor to the client right edge so native input follows interactive resizing.
    // A dialog can move the controls to another portal, so look up the current button.
    const observer = new ResizeObserver(() => {
      const rect = document.querySelector('[data-window-maximize]')?.getBoundingClientRect()
      if (!rect?.width) return
      // innerWidth rounds to whole CSS pixels on fractional display scales.
      const edge = document.documentElement.getBoundingClientRect().right
      const { left, right, top, bottom } = rect
      void invoke('set_maximize_target', {
        bounds: { left: left - edge, right: right - edge, top, bottom }
      })
    })
    observer.observe(document.documentElement)
    const button = document.querySelector('[data-window-maximize]')
    if (button) observer.observe(button)
    // Subscribe before the initial read so a restore during startup can't be missed.
    void Promise.all(listeners).then(read)
    return () => {
      stopped = true
      window.removeEventListener('focus', read)
      window.removeEventListener('blur', read)
      observer.disconnect()
      for (const listener of listeners) void listener.then((stop) => stop())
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
