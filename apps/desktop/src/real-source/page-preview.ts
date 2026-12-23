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

/** Probe only local, fixed documents. A blocked control, missing policy or
 * privileged child leaves ordinary file links in every Session pane. */
export async function pagePreviewAvailable(): Promise<boolean> {
  if (!isWindowsPlatform) return isMacPlatform
  try {
    const checks = await Promise.all([checkFrame('control'), checkFrame('offline')])
    return await invoke<boolean>('page_preview_ready', { isolated: checks.every(Boolean) })
  } catch {
    return false
  }
}
