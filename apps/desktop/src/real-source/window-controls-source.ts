import { getCurrentWindow } from '@tauri-apps/api/window'

type WindowState = { maximized: boolean; active: boolean }

export function windowControlsSource() {
  const host = getCurrentWindow()

  function follow(update: (state: WindowState) => void) {
    let revision = 0
    let stopped = false
    const read = async () => {
      const request = ++revision
      const maximized = await host.isMaximized()
      const active = document.hasFocus()
      if (!stopped && request === revision) update({ maximized, active })
    }
    // WebView2 can regain focus after restore without a matching Tauri focus event.
    window.addEventListener('focus', read)
    window.addEventListener('blur', read)
    const listeners = [host.onResized(read)]
    // Subscribe before the initial read so a restore during startup can't be missed.
    void Promise.all(listeners).then(read)
    return () => {
      stopped = true
      window.removeEventListener('focus', read)
      window.removeEventListener('blur', read)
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
