import { invoke } from '@tauri-apps/api/core'
import { isWindowsPlatform } from '@/lib/desktop-platform'
import { isMacPlatform } from '@/lib/platform-keys'

function checkFrame(name: 'control' | 'offline'): Promise<boolean> {
  return new Promise((resolve) => {
    const frame = document.createElement('iframe')
    const finish = (passed: boolean) => {
      clearTimeout(timer)
      window.removeEventListener('message', receive)
      frame.remove()
      resolve(passed)
    }
    function receive(event: MessageEvent) {
      if (event.source && event.source === frame.contentWindow)
        finish(event.origin === 'null' && event.data === 'preview:isolated')
    }
    const timer = setTimeout(() => finish(false), 2000)
    frame.hidden = true
    frame.sandbox.add('allow-scripts')
    frame.referrerPolicy = 'no-referrer'
    frame.src = 'http://page-preview.guard.localhost/check/' + name
    window.addEventListener('message', receive)
    document.body.append(frame)
  })
}

function boundedInvoke(isolated: boolean, remainingMs: number): Promise<boolean> {
  if (remainingMs <= 0) {
    // Keep the host fail-closed if the local startup handshake already timed out.
    void invoke<boolean>('page_preview_ready', { isolated: false }).catch(() => {})
    return Promise.resolve(false)
  }
  return new Promise((resolve) => {
    let settled = false
    let timedOut = false
    const finish = (ready: boolean) => {
      if (settled) return
      settled = true
      clearTimeout(timer)
      resolve(ready)
    }
    const timer = setTimeout(() => {
      timedOut = true
      // Immediately latch the host closed on timeout rather than waiting for a stuck invoke.
      void invoke<boolean>('page_preview_ready', { isolated: false }).catch(() => {})
      finish(false)
    }, remainingMs)
    invoke<boolean>('page_preview_ready', { isolated }).then(
      (ready) => {
        if (timedOut) {
          if (ready) void invoke<boolean>('page_preview_ready', { isolated: false }).catch(() => {})
          return
        }
        finish(Boolean(ready))
      },
      () => finish(false)
    )
  })
}

/** Probe only local, fixed documents. A blocked control, missing policy or
 * privileged child leaves ordinary file links in every Session pane. */
export async function pagePreviewAvailable(): Promise<boolean> {
  if (!isWindowsPlatform) return isMacPlatform
  const deadline = Date.now() + 2500
  try {
    const checks = await Promise.all([checkFrame('control'), checkFrame('offline')])
    return await boundedInvoke(checks.every(Boolean), deadline - Date.now())
  } catch {
    return false
  }
}
